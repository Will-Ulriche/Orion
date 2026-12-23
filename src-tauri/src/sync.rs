// ============================================================
// sync.rs — Moteur Offline-First & Synchronisation
// Session 3 — Orion
// ============================================================
//
// Architecture :
//   Outbox (pending_mutations)  →  Supabase   (SQLite → Cloud)
//   Supabase                    →  Inbox       (Cloud → SQLite)
//
// Déclenchement :
//   - Automatique : toutes les 5 minutes si connexion disponible
//   - Manuel      : via la commande Tauri `trigger_sync`
//
// Règles fondamentales respectées :
//   - SQLite est la base opérationnelle, jamais contournée
//   - Mutation non confirmée → reste PENDING (jamais perdue)
//   - Idempotence : re-envoi safe grâce aux UUIDs stables
//   - Conflits critiques jamais écrasés silencieusement
// ============================================================

use base64::{engine::general_purpose::STANDARD, Engine as _};
use dotenvy::dotenv;
use reqwest::Client;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::env;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::Mutex as TokioMutex;

/// Verrou garantissant l'exclusion mutuelle des cycles de synchronisation.
/// Empêche strictement deux cycles simultanés (ex: auto vs manuel vs reconnexion).
static SYNC_RUN_MUTEX: TokioMutex<()> = TokioMutex::const_new(());

/// JWT utilisateur courant pour les appels REST (jamais persisté, jamais service_role).
static SYNC_ACCESS_TOKEN: Mutex<Option<String>> = Mutex::new(None);

/// Établissement actif associé au contexte de synchronisation courant.
static SYNC_CURRENT_SCHOOL_ID: Mutex<Option<String>> = Mutex::new(None);

pub fn set_sync_school_id(school_id: Option<String>) {
    let sanitized = school_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "school-main");
    if let Ok(mut guard) = SYNC_CURRENT_SCHOOL_ID.lock() {
        *guard = sanitized;
    }
}

pub fn current_sync_school_id() -> Option<String> {
    SYNC_CURRENT_SCHOOL_ID.lock().ok().and_then(|g| g.clone())
}

pub fn resolve_sync_school_id(db_path: &PathBuf) -> Option<String> {
    #[cfg(not(test))]
    {
        let db_opt = Connection::open(db_path).ok();
        let school_exists = |sid: &str| -> bool {
            db_opt
                .as_ref()
                .and_then(|conn| {
                    conn.query_row(
                        "SELECT 1 FROM schools WHERE id = ?1",
                        rusqlite::params![sid],
                        |_| Ok(()),
                    )
                    .ok()
                })
                .is_some()
        };
        if let Some(sid) = current_sync_school_id() {
            if school_exists(&sid) {
                return Some(sid);
            }
        }
        if let Ok(guard) = crate::auth_guard::CURRENT_SESSION.lock() {
            if let Some(ref s) = *guard {
                if !s.school_id.is_empty() && s.school_id != "school-main" && school_exists(&s.school_id) {
                    return Some(s.school_id.clone());
                }
            }
        }
    }
    if let Ok(conn) = Connection::open(db_path) {
        if let Ok(sid) = conn.query_row(
            "SELECT id FROM schools WHERE id != 'school-main' ORDER BY created_at DESC, rowid DESC LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        ) {
            return Some(sid);
        }
    }
    None
}

/// Identifiant canonique de la ligne d'état du moteur.
/// Toutes les lectures/écritures sur `sync_state` ciblent cette ligne, ce qui
/// rend les compteurs et le statut persistants même quand aucun cycle n'a
/// encore réussi.
const SYNC_STATE_ID: &str = "local-device";

/// Tables parentes dont l'insertion doit précéder celle des enfants,
/// sinon PostgreSQL rejette l'enfant sur une violation de clé étrangère.
#[allow(dead_code)]
pub(crate) const DEPENDENCY_ORDER: [(&str, u8); 27] = [
    ("schools", 0),
    ("sections", 1),
    ("levels", 2),
    ("series", 3),
    ("academic_years", 1),
    ("classes", 4),
    ("staff", 4),
    ("students", 5),
    ("enrollments", 6),
    ("enrollment_history", 7),
    ("fee_structures", 8),
    ("payments", 9),
    // Session 5 — Module pédagogique
    ("subjects", 8),
    ("grade_types", 8),
    ("grading_periods", 9),
    ("class_subjects", 9),
    ("teacher_assignments", 9),
    ("timetable_slots", 9),
    ("grades", 10),
    // Session 6 — Module bibliothèque
    ("library_categories", 11),
    ("library_books", 12),
    ("library_readers", 12),
    ("library_copies", 13),
    ("library_loans", 14),
    ("library_returns", 15),
    ("library_penalties", 15),
    ("library_reservations", 15),
];

// ──────────────────────────────────────────────
// Types publics exposés aux Tauri commands
// ──────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatus {
    pub engine_status: String, // IDLE | SYNCING | ERROR | OFFLINE
    pub last_sync_at: Option<String>,
    pub pending_count: i64,  // Mutations en attente d'envoi
    pub failed_count: i64,   // Mutations échouées
    pub conflict_count: i64, // Conflits en attente de résolution
    pub inbox_pending: i64,  // Changements entrants non appliqués
    pub is_online: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingMutation {
    pub id: String,
    pub school_id: Option<String>,
    pub entity_type: String,
    pub entity_id: String,
    pub operation: String,
    pub status: String,
    pub attempt_count: i64,
    pub created_at: String,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxConflict {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub operation: String,
    pub local_data: Option<Value>,
    pub remote_data: Value,
    pub received_at: String,
}

// ──────────────────────────────────────────────
// Boucle de synchronisation automatique
// Tournera en arrière-plan toutes les 5 minutes
// ──────────────────────────────────────────────

/// Refuse une clé JWT dont le claim `role` est `service_role`.
/// Une variable d'environnement non préfixée `VITE_` n'est pas secrète
/// dans un binaire Tauri distribué : on ne l'utilise jamais si elle est privilégiée.
fn jwt_role_claim(token: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let padded = match payload.len() % 4 {
        2 => format!("{}==", payload.replace('-', "+").replace('_', "/")),
        3 => format!("{}=", payload.replace('-', "+").replace('_', "/")),
        0 => payload.replace('-', "+").replace('_', "/"),
        _ => return None,
    };
    let bytes = STANDARD.decode(padded).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value
        .get("role")
        .and_then(|r| r.as_str())
        .map(str::to_string)
}

fn reject_privileged_jwt(token: &str) -> Result<(), String> {
    if jwt_role_claim(token).as_deref() == Some("service_role") {
        Err("Clé Supabase privilégiée refusée. Utilisez uniquement la clé anon et le JWT utilisateur.".into())
    } else {
        Ok(())
    }
}

pub fn set_sync_access_token(token: Option<String>) {
    let sanitized = token
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && t != "offline");
    if let Some(ref t) = sanitized {
        if reject_privileged_jwt(t).is_err() {
            if let Ok(mut guard) = SYNC_ACCESS_TOKEN.lock() {
                *guard = None;
            }
            return;
        }
    }
    if let Ok(mut guard) = SYNC_ACCESS_TOKEN.lock() {
        *guard = sanitized;
    }
}

pub fn current_sync_access_token() -> Option<String> {
    SYNC_ACCESS_TOKEN.lock().ok().and_then(|g| g.clone())
}

pub(crate) fn get_supabase_config() -> Result<(String, String), String> {
    let _ = dotenv();
    // Compile-time : uniquement les variables publiques VITE_*.
    // Runtime : URL + clé anon. Jamais SUPABASE_SERVICE_ROLE_KEY.
    let supabase_url = env::var("VITE_SUPABASE_URL")
        .ok()
        .or_else(|| env::var("SUPABASE_URL").ok())
        .or_else(|| option_env!("VITE_SUPABASE_URL").map(String::from))
        .unwrap_or_else(|| "https://reyxonfhvlybjhxlthvy.supabase.co".to_string());

    let supabase_anon_key = env::var("VITE_SUPABASE_ANON_KEY")
        .ok()
        .or_else(|| env::var("SUPABASE_ANON_KEY").ok())
        .or_else(|| option_env!("VITE_SUPABASE_ANON_KEY").map(String::from))
        .unwrap_or_else(|| "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJzdXBhYmFzZSIsInJlZiI6InJleXhvbmZodmx5YmpoeGx0aHZ5Iiwicm9sZSI6ImFub24iLCJpYXQiOjE3OTA1NDg1MDIsImV4cCI6MjEwNjEyNDUwMn0.E1r_pWl09sqbr0pjakApgC2YgSXzfsuOLoSFmk5efaw".to_string());

    reject_privileged_jwt(&supabase_anon_key)?;
    Ok((supabase_url, supabase_anon_key))
}

pub fn start_sync_loop(db_path: PathBuf) {
    tauri::async_runtime::spawn(async move {
        let (supabase_url, supabase_anon_key) = match get_supabase_config() {
            Ok(cfg) => cfg,
            Err(e) => {
                println!(
                    "[Sync] Configuration Supabase absente ({}). Moteur en attente.",
                    e
                );
                return;
            }
        };

        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("[Sync] Impossible de construire le client HTTP");

        println!("[Sync] Moteur démarré. Cycle : 5 minutes.");

        loop {
            // Attendre 5 minutes entre chaque cycle automatique
            tokio::time::sleep(Duration::from_secs(300)).await;

            println!("[Sync] Cycle automatique démarré.");
            let access_token = current_sync_access_token();
            run_sync_cycle(
                &db_path,
                &client,
                &supabase_url,
                &supabase_anon_key,
                access_token.as_deref(),
            )
            .await;
        }
    });
}

// ──────────────────────────────────────────────
// Cycle de synchronisation complet
// Appelé par la boucle automatique ET par le bouton manuel
// ──────────────────────────────────────────────

pub async fn run_sync_cycle(
    db_path: &PathBuf,
    client: &Client,
    supabase_url: &str,
    supabase_anon_key: &str,
    // JWT de l'utilisateur connecté. Utilisé dans Authorization pour que RLS
    // s'applique avec l'identité réelle de l'utilisateur (pas le rôle anon).
    // Si absent (hors-ligne ou session expirée), le cycle est annulé.
    access_token: Option<&str>,
) {
    // Empêcher strictement deux cycles simultanés (ex: auto vs manuel vs reconnexion)
    let _guard = match SYNC_RUN_MUTEX.try_lock() {
        Ok(guard) => guard,
        Err(_) => {
            println!("[Sync] Un cycle de synchronisation est déjà en cours d'exécution. Appel simultané ignoré.");
            return;
        }
    };

    execute_sync_cycle_locked(db_path, client, supabase_url, supabase_anon_key, access_token).await;
}

/// Corps effectif du cycle de synchronisation exécuté sous le verrou `SYNC_RUN_MUTEX`.
pub(crate) async fn execute_sync_cycle_locked(
    db_path: &PathBuf,
    client: &Client,
    supabase_url: &str,
    supabase_anon_key: &str,
    access_token: Option<&str>,
) {
    ensure_sync_state(db_path);

    // Sans JWT utilisateur, impossible de respecter RLS — on ne synchronise pas.
    let bearer_token = match access_token {
        Some(t) if !t.is_empty() => t,
        _ => {
            update_engine_status(
                db_path,
                "OFFLINE",
                Some("Session utilisateur absente. Connectez-vous pour synchroniser."),
            );
            println!("[Sync] Pas de JWT utilisateur. Cycle annulé.");
            return;
        }
    };

    // 1. Vérifier la connectivité avant de commencer
    if !check_connectivity(client, supabase_url, supabase_anon_key).await {
        update_engine_status(db_path, "OFFLINE", Some("Supabase inaccessible."));
        println!("[Sync] Hors ligne. Cycle annulé.");
        return;
    }

    update_engine_status(db_path, "SYNCING", None);

    // 2. Outbound : envoyer les mutations locales vers Supabase
    let outbound_result = process_outbox(
        db_path,
        client,
        supabase_url,
        supabase_anon_key,
        bearer_token,
    )
    .await;

    // 3. Inbound : récupérer les changements distants depuis Supabase
    let inbound_result = process_inbox(
        db_path,
        client,
        supabase_url,
        supabase_anon_key,
        bearer_token,
    )
    .await;

    // 4. Résumer les échecs résiduels : le cycle peut être « réussi » côté
    //    réseau tout en laissant des mutations en FAILED. Sans ça, `last_error`
    //    restait nul et l'interface n'affichait aucun signal d'échec.
    let residual = residual_failure_summary(db_path);

    let has_error = outbound_result.is_err() || inbound_result.is_err() || residual.is_some();
    let status = if has_error { "ERROR" } else { "IDLE" };
    let error_msg = match (outbound_result, inbound_result) {
        (Err(e), _) => Some(e),
        (_, Err(e)) => Some(e),
        (Ok(_), Ok(warning)) => warning.or(residual),
    };

    update_engine_status(db_path, status, error_msg.as_deref());
    if !has_error {
        update_last_sync_timestamp(db_path);
    }

    println!("[Sync] Cycle terminé. Statut : {}", status);
}

// ──────────────────────────────────────────────
// Vérification de connectivité
// Un HEAD vers l'endpoint Supabase suffit
// ──────────────────────────────────────────────

async fn check_connectivity(client: &Client, supabase_url: &str, supabase_key: &str) -> bool {
    let health_url = format!("{}/rest/v1/", supabase_url);
    match client
        .get(&health_url)
        .header("apikey", supabase_key)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(res) => !res.status().is_server_error(),
        Err(_) => false,
    }
}

// ──────────────────────────────────────────────
// OUTBOUND — Envoi des mutations locales vers Supabase
// Traitement par lot de 20 pour éviter les timeouts
// ──────────────────────────────────────────────

fn format_http_error(status: u16, body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        let msg = v
            .get("message")
            .or_else(|| v.get("error"))
            .or_else(|| v.get("error_description"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        let details = v.get("details").and_then(|x| x.as_str()).unwrap_or("");
        let hint = v.get("hint").and_then(|x| x.as_str()).unwrap_or("");
        let mut parts = Vec::new();
        if !msg.is_empty() {
            parts.push(msg.to_string());
        }
        if !details.is_empty() {
            parts.push(details.to_string());
        }
        if !hint.is_empty() {
            parts.push(format!("Indice : {}", hint));
        }
        if !parts.is_empty() {
            return format!("HTTP {} : {}", status, parts.join(" — "));
        }
    }
    let clean = body.trim();
    if clean.is_empty() {
        format!("HTTP {}", status)
    } else if clean.len() > 300 {
        format!("HTTP {} : {}…", status, clean.chars().take(300).collect::<String>())
    } else {
        format!("HTTP {} : {}", status, clean)
    }
}

fn recover_stale_syncing_mutations(db_path: &PathBuf) {
    if let Ok(db) = Connection::open(db_path) {
        let _ = db.execute(
            "UPDATE pending_mutations SET status = 'PENDING' WHERE status = 'SYNCING'",
            [],
        );
    }
}

fn sanitize_outbox_payload(entity_type: &str, payload: &Value) -> Value {
    let mut sanitized = payload.clone();
    // La table Supabase `enrollment_history` n'a pas de colonne `school_id`
    // (le rattachement à l'école passe par `enrollment_id`).
    if entity_type == "enrollment_history" {
        if let Some(obj) = sanitized.as_object_mut() {
            obj.remove("school_id");
        }
    }
    sanitized
}

async fn process_outbox(
    db_path: &PathBuf,
    client: &Client,
    supabase_url: &str,
    supabase_anon_key: &str,
    bearer_token: &str,
) -> Result<(), String> {
    recover_stale_syncing_mutations(db_path);

    let mut deferred_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut total_processed = 0usize;

    loop {
        let mutations = load_pending_mutations(db_path)?
            .into_iter()
            .filter(|(id, _, _, _, _, _)| !deferred_ids.contains(id))
            .collect::<Vec<_>>();

        if mutations.is_empty() {
            if total_processed == 0 && deferred_ids.is_empty() {
                println!("[Outbox] Aucune mutation à envoyer.");
            }
            break;
        }

        println!("[Outbox] {} mutation(s) à traiter dans ce lot.", mutations.len());

        for (id, entity_type, operation, payload_str, attempt_count, school_id_col) in mutations {
            total_processed += 1;

            // Limiter les tentatives : après 5 échecs, on passe en FAILED définitif
            if attempt_count >= 5 {
                mark_mutation_exhausted(
                    db_path,
                    &id,
                    "Nombre maximal de tentatives atteint (5/5). Intervention requise.",
                );
                deferred_ids.insert(id);
                continue;
            }

            let payload: Value = match serde_json::from_str(&payload_str) {
                Ok(v) => v,
                Err(e) => {
                    mark_mutation(
                        db_path,
                        &id,
                        "FAILED",
                        Some(&format!("JSON invalide : {}", e)),
                    );
                    deferred_ids.insert(id);
                    continue;
                }
            };

            // Résoudre le school_id même pour les anciennes mutations sans colonne renseignée
            let effective_school_id = school_id_col
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    payload
                        .get("school_id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                });

            // Ne pas envoyer d'enfant tant qu'un parent réel n'est pas passé : l'erreur
            // foreign key qui en résulterait serait sans rapport avec la cause réelle.
            // La détection des parents bloquants est ciblée par dépendances réelles et par école.
            let blocked_by = blocking_parents(db_path, &entity_type, effective_school_id.as_deref());
            if !blocked_by.is_empty() {
                let reason = format!("En attente du parent : {}", blocked_by.join(", "));
                mark_mutation_error(db_path, &id, &reason);
                println!("[Outbox] ⏸ {} ({}) — {}", entity_type, id, reason);
                deferred_ids.insert(id);
                continue;
            }

            let next_attempt = attempt_count + 1;
            increment_attempt(db_path, &id);

            let endpoint = format!("{}/rest/v1/{}", supabase_url, entity_type);

            let headers = |b: reqwest::RequestBuilder| {
                // apikey : clé anon publique (identificateur du projet Supabase).
                // Authorization : JWT utilisateur → RLS s'applique avec son identité réelle.
                b.header("apikey", supabase_anon_key)
                    .header("Authorization", format!("Bearer {}", bearer_token))
                    .header("Content-Type", "application/json")
                    .header("Prefer", "return=minimal")
                    // En-tête d'idempotence : permet au serveur d'ignorer un doublon
                    .header("X-Mutation-Id", &id)
            };

            let is_write = operation == "INSERT" || operation == "UPSERT" || operation == "UPDATE";
            let outgoing_payload = sanitize_outbox_payload(&entity_type, &payload);
            let record_id = payload
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::to_string);

            let res = match operation.as_str() {
                "INSERT" | "UPSERT" => {
                    let post_url = if entity_type == "timetable_slots" {
                        format!("{}?on_conflict=academic_year_id,class_id,day_of_week,slot_index", endpoint)
                    } else {
                        format!("{}?on_conflict=id", endpoint)
                    };
                    headers(client.post(post_url).json(&outgoing_payload))
                        .send()
                        .await
                }
                "UPDATE" => match &record_id {
                    Some(rid) => {
                        headers(
                            client
                                .patch(format!("{}?id=eq.{}", endpoint, rid))
                                .json(&outgoing_payload),
                        )
                        .send()
                        .await
                    }
                    None => {
                        mark_mutation(db_path, &id, "FAILED", Some("UPDATE sans champ 'id'"));
                        deferred_ids.insert(id);
                        continue;
                    }
                },
                "DELETE" => match &record_id {
                    Some(rid) => {
                        headers(client.delete(format!("{}?id=eq.{}", endpoint, rid)))
                            .send()
                            .await
                    }
                    None => {
                        mark_mutation(db_path, &id, "FAILED", Some("DELETE sans champ 'id'"));
                        deferred_ids.insert(id);
                        continue;
                    }
                },
                _ => {
                    mark_mutation(db_path, &id, "FAILED", Some("Opération inconnue"));
                    deferred_ids.insert(id);
                    continue;
                }
            };

            let mut res = match res {
                Ok(r) => r,
                Err(e) => {
                    // Indisponibilité réseau : ne pas consommer de tentative.
                    decrement_attempt(db_path, &id);
                    let err_msg = format!("Erreur réseau : {}", e);
                    mark_mutation_error(db_path, &id, &err_msg);
                    eprintln!("[Outbox] Erreur réseau : {}", e);
                    return Err(err_msg);
                }
            };

            // Repli d'idempotence : PostgREST n'honore pas `on_conflict` selon la
            // version déployée, et un rejeu d'une création déjà appliquée répond
            // alors 409 (doublon de clé primaire). On repasse en PATCH ciblé, ce
            // qui est correct sur toutes les versions.
            if res.status().as_u16() == 409 && is_write {
                if let Some(rid) = &record_id {
                    eprintln!(
                        "[Outbox] Doublon {} {} — bascule en mise à jour.",
                        entity_type, rid
                    );
                    res = match headers(
                        client
                            .patch(format!("{}?id=eq.{}", endpoint, rid))
                            .json(&payload),
                    )
                    .send()
                    .await
                    {
                        Ok(r) => r,
                        Err(e) => {
                            decrement_attempt(db_path, &id);
                            let err_msg = format!("Erreur réseau (repli PATCH) : {}", e);
                            mark_mutation_error(db_path, &id, &err_msg);
                            eprintln!("[Outbox] {}", err_msg);
                            return Err(err_msg);
                        }
                    };
                }
            }

            // Idempotence : une suppression rejouée sur une ligne déjà absente côté
            // serveur est un succès (l'état final est celui attendu).
            if res.status().as_u16() == 404 && operation == "DELETE" {
                println!(
                    "[Outbox] ✓ Mutation {} déjà absente côté serveur (DELETE idempotent).",
                    id
                );
                mark_mutation(db_path, &id, "SYNCED", None);
                continue;
            }

            if res.status().is_success() {
                println!("[Outbox] ✓ Mutation {} synchronisée.", id);
                mark_mutation(db_path, &id, "SYNCED", None);
            } else if res.status().is_client_error() {
                let status = res.status().as_u16();
                let body = res.text().await.unwrap_or_default();
                if status == 401 {
                    // IMPORTANT : Si le JWT a expiré ou n'est plus autorisé (401),
                    // ce n'est PAS un échec définitif de la mutation.
                    // On annule l'incrémentation d'attempt_count, la mutation reste
                    // en PENDING avec son payload et identifiant stables intacts,
                    // et on interrompt immédiatement le cycle pour attendre le renouvellement du JWT.
                    decrement_attempt(db_path, &id);
                    let error = "Session expirée ou non autorisée (401). En attente du renouvellement du jeton utilisateur.".to_string();
                    eprintln!("[Outbox] ✗ Mutation {} : {}", id, error);
                    mark_mutation_error(db_path, &id, &error);
                    return Err(error);
                } else if status == 408 || status == 429 {
                    let detail = format_http_error(status, &body);
                    if next_attempt >= 5 {
                        let error = format!("Échec après 5 tentatives ({})", detail);
                        eprintln!("[Outbox] ✗ Mutation {} : {}", id, error);
                        mark_mutation(db_path, &id, "FAILED", Some(&error));
                    } else {
                        let error = format!(
                            "Erreur temporaire {} ({}/5) — Nouvelle tentative prévue : {}",
                            status, next_attempt, detail
                        );
                        eprintln!("[Outbox] ✗ Mutation {} : {}", id, error);
                        mark_mutation_error(db_path, &id, &error);
                    }
                    deferred_ids.insert(id);
                } else {
                    let error = format!("Erreur client {}: {}", status, format_http_error(status, &body));
                    eprintln!("[Outbox] ✗ Mutation {} : {}", id, error);
                    mark_mutation(db_path, &id, "FAILED", Some(&error));
                    deferred_ids.insert(id);
                }
            } else {
                // Erreur serveur (5xx) → on réessaie jusqu'à 5 tentatives, puis FAILED explicite
                let status = res.status().as_u16();
                let body = res.text().await.unwrap_or_default();
                let detail = format_http_error(status, &body);
                if next_attempt >= 5 {
                    let error = format!("Échec serveur après 5 tentatives ({})", detail);
                    eprintln!("[Outbox] ✗ Mutation {} : {}", id, error);
                    mark_mutation(db_path, &id, "FAILED", Some(&error));
                } else {
                    let error = format!(
                        "Erreur serveur {} ({}/5) — Nouvelle tentative prévue : {}",
                        status, next_attempt, detail
                    );
                    eprintln!("[Outbox] ✗ Mutation {} : {}", id, error);
                    mark_mutation_error(db_path, &id, &error);
                }
                deferred_ids.insert(id);
            }
        }
    }

    Ok(())
}

// ──────────────────────────────────────────────
// INBOUND — Récupération des changements distants
// Utilise un cursor (dernière version connue) pour l'incrémental
// ──────────────────────────────────────────────

/// Taille de page pour la synchronisation entrante (PostgREST REST API)
pub const INBOUND_PAGE_SIZE: usize = 500;

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_i = i64::from(m);
    let doy = (153 * (m_i + if m_i > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn parse_http_date_header_to_iso_cursor(header_val: &str) -> Option<String> {
    // Format RFC 2822 / IMF-fixdate : "Tue, 01 Dec 2026 09:30:00 GMT"
    let after_comma = header_val.split(',').nth(1)?.trim();
    let parts: Vec<&str> = after_comma.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    let day: u32 = parts[0].parse().ok()?;
    let month: u32 = match parts[1] {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = parts[2].parse().ok()?;
    let time_parts: Vec<&str> = parts[3].split(':').collect();
    if time_parts.len() != 3 {
        return None;
    }
    let hour: i64 = time_parts[0].parse().ok()?;
    let min: i64 = time_parts[1].parse().ok()?;
    let sec: i64 = time_parts[2].parse().ok()?;
    let days = days_from_civil(year, month, day);
    let epoch = days * 86_400 + hour * 3600 + min * 60 + sec;
    Some(format_iso(epoch - CURSOR_LAG_SECONDS))
}

/// Récupère les changements distants avec pagination complète par table.
/// Retourne `Ok(None)` si tout s'est bien passé, `Ok(Some(avertissement))`
/// si au moins une table a été ignorée pour incompatibilité de schéma,
/// et `Err` en cas de panne réseau, serveur ou SQLite (le curseur n'est alors PAS avancé).
pub(crate) async fn process_inbox(
    db_path: &PathBuf,
    client: &Client,
    supabase_url: &str,
    supabase_anon_key: &str,
    bearer_token: &str,
) -> Result<Option<String>, String> {
    let last_cursor = load_inbound_cursor(db_path).unwrap_or_default();

    // Tables synchronisables et colonne servant de curseur incrémental.
    // L'ordre suit les dépendances parent-enfant :
    // schools -> sections -> levels -> series -> academic_years -> classes -> staff -> students -> enrollments -> fee_structures -> payments.
    // `enrollment_history` n'a pas de `updated_at` côté Supabase : son horodatage est `changed_at`.
    let tables: [(&str, &str); 27] = [
        ("schools", "updated_at"),
        ("sections", "updated_at"),
        ("levels", "updated_at"),
        ("series", "updated_at"),
        ("staff", "updated_at"),
        ("academic_years", "updated_at"),
        ("classes", "updated_at"),
        ("students", "updated_at"),
        ("enrollments", "updated_at"),
        ("enrollment_history", "changed_at"),
        ("fee_structures", "updated_at"),
        ("payments", "updated_at"),
        // Session 5 — Module pédagogique
        ("subjects", "updated_at"),
        ("grade_types", "updated_at"),
        ("grading_periods", "updated_at"),
        ("class_subjects", "updated_at"),
        ("teacher_assignments", "updated_at"),
        ("timetable_slots", "updated_at"),
        ("grades", "updated_at"),
        // Session 6 — Module bibliothèque (l'ordre suit les clés étrangères)
        ("library_categories", "updated_at"),
        ("library_books", "updated_at"),
        ("library_readers", "updated_at"),
        ("library_copies", "updated_at"),
        ("library_loans", "updated_at"),
        ("library_returns", "updated_at"),
        ("library_penalties", "updated_at"),
        ("library_reservations", "updated_at"),
    ];

    let mut degraded: Vec<String> = Vec::new();
    let mut storage_errors: Vec<String> = Vec::new();
    let mut server_cursor: Option<String> = None;

    for (table, version_col) in &tables {
        let mut offset = 0usize;
        let mut total_table_records = 0usize;

        // Pagination complète jusqu'à épuisement des résultats
        loop {
            let url = if last_cursor.is_empty() {
                // Première sync : tout récupérer page par page avec tri déterministe
                format!(
                    "{}/rest/v1/{}?order={}.asc,id.asc&limit={}&offset={}",
                    supabase_url, table, version_col, INBOUND_PAGE_SIZE, offset
                )
            } else {
                // Sync incrémentale : enregistrements modifiés après last_cursor
                format!(
                    "{}/rest/v1/{}?{}=gt.{}&order={}.asc,id.asc&limit={}&offset={}",
                    supabase_url,
                    table,
                    version_col,
                    last_cursor,
                    version_col,
                    INBOUND_PAGE_SIZE,
                    offset
                )
            };

            let res = client
                .get(&url)
                // apikey : clé anon publique. Authorization : JWT utilisateur pour RLS.
                .header("apikey", supabase_anon_key)
                .header("Authorization", format!("Bearer {}", bearer_token))
                .send()
                .await;

            match res {
                Ok(response) if response.status().is_success() => {
                    if let Some(date_hdr) = response
                        .headers()
                        .get("date")
                        .and_then(|v| v.to_str().ok())
                    {
                        if let Some(parsed_cursor) = parse_http_date_header_to_iso_cursor(date_hdr) {
                            server_cursor = Some(parsed_cursor);
                        }
                    }

                    let rows = response.json::<Vec<Value>>().await.map_err(|e| {
                        format!(
                            "Erreur décodage JSON pour {} (offset {}) : {}",
                            table, offset, e
                        )
                    })?;

                    let page_len = rows.len();
                    total_table_records += page_len;

                    if let Err(err_msg) = store_inbox_items_result(db_path, table, &rows) {
                        eprintln!("[Inbox] Erreur SQL stockage {} : {}", table, err_msg);
                        storage_errors.push(format!("{} : {}", table, err_msg));
                    }

                    println!(
                        "[Inbox] {} : page reçue (offset {}, {} enregistrement(s), total {}).",
                        table, offset, page_len, total_table_records
                    );

                    offset += page_len;

                    // Si la page contient moins de INBOUND_PAGE_SIZE éléments,
                    // tous les enregistrements disponibles ont été épuisés.
                    if page_len < INBOUND_PAGE_SIZE {
                        break;
                    }
                }
                Ok(response) if response.status().as_u16() == 404 => {
                    // Table non encore dans Supabase → on ignore silencieusement
                    break;
                }
                Ok(response) if response.status().as_u16() == 401 => {
                    eprintln!("[Inbox] Session expirée ou non autorisée (401) sur table {}.", table);
                    return Err("Session expirée ou non autorisée (401) lors de la réception entrante.".to_string());
                }
                // Incompatibilité de schéma (table ou colonne absente) : on signale
                // mais on ne bloque pas les autres tables.
                Ok(response) if response.status().is_client_error() => {
                    let status = response.status().as_u16();
                    let body = response.text().await.unwrap_or_default();
                    eprintln!("[Inbox] Table {} ignorée ({}): {}", table, status, body);
                    degraded.push(format!("{} ({})", table, status));
                    break;
                }
                Ok(response) => {
                    // Erreur serveur : échec réel du cycle, on remonte sans avancer le curseur
                    let status = response.status().as_u16();
                    let body = response.text().await.unwrap_or_default();
                    eprintln!(
                        "[Inbox] Erreur {} pour la table {} (offset {}) : {}",
                        status, table, offset, body
                    );
                    return Err(format!(
                        "Erreur {} sur la table {} (offset {}) : {}",
                        status, table, offset, body
                    ));
                }
                Err(e) => {
                    eprintln!(
                        "[Inbox] Erreur réseau pour {} (offset {}) : {}",
                        table, offset, e
                    );
                    return Err(format!(
                        "Erreur réseau inbound (table {}, offset {}) : {}",
                        table, offset, e
                    ));
                }
            }
        }
    }

    if !storage_errors.is_empty() {
        return Err(format!(
            "Erreur stockage sync_inbox ({}) : curseur non avancé.",
            storage_errors.join(" ; ")
        ));
    }

    // Appliquer tous les items de l'inbox dans SQLite jusqu'à épuisement
    let apply_failures = apply_inbox_items(db_path);
    if apply_failures > 0 {
        return Err(format!(
            "{} item(s) inbox non appliqué(s) : curseur non avancé.",
            apply_failures
        ));
    }

    // Avancer le curseur de synchronisation SEULEMENT si toutes les pages
    // et tables ont été stockées et appliquées sans aucune erreur.
    if !degraded.is_empty() {
        return Ok(Some(format!(
            "Synchronisation entrante partielle (curseur non avancé) — table(s) ignorée(s) : {}.",
            degraded.join(", ")
        )));
    }

    let new_cursor = server_cursor.unwrap_or_else(inbound_cursor);
    save_inbound_cursor(db_path, &new_cursor);

    Ok(None)
}

// ──────────────────────────────────────────────
// Application des items de l'inbox dans SQLite
// ──────────────────────────────────────────────

fn apply_inbox_items(db_path: &PathBuf) -> usize {
    let mut db = match Connection::open(db_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[Inbox] Impossible d'ouvrir SQLite : {}", e);
            return 1;
        }
    };

    // Réactiver une fois au début de la passe les items précédemment en FAILED
    // (ex. parent manquant ou table nouvellement prise en charge). Comme tout item
    // qui échoue durant cette passe repasse immédiatement en FAILED, la boucle ci-dessous
    // termine toujours.
    let _ = db.execute(
        "UPDATE sync_inbox SET status = 'PENDING', error_message = NULL WHERE status = 'FAILED'",
        [],
    );

    let mut failed = 0usize;

    // Traiter l'ensemble des items en attente par lots jusqu'à épuisement complet,
    // dans l'ordre strict des dépendances parent -> enfant (inverse pour DELETE).
    loop {
        let items: Vec<(String, String, String, String, String, Option<String>)> = {
            let mut stmt = match db.prepare(
                "SELECT id, entity_type, entity_id, operation, payload, school_id
                 FROM sync_inbox
                 WHERE status = 'PENDING'
                 ORDER BY
                   CASE WHEN operation = 'DELETE' THEN 1 ELSE 0 END ASC,
                   CASE
                     WHEN operation = 'DELETE' THEN
                       -(CASE entity_type
                           WHEN 'schools' THEN 0
                           WHEN 'sections' THEN 1
                           WHEN 'levels' THEN 2
                           WHEN 'series' THEN 3
                           WHEN 'academic_years' THEN 1
                           WHEN 'classes' THEN 4
                           WHEN 'staff' THEN 4
                           WHEN 'students' THEN 5
                           WHEN 'enrollments' THEN 6
                           WHEN 'enrollment_history' THEN 7
                           WHEN 'fee_structures' THEN 8
                           WHEN 'payments' THEN 9
                           WHEN 'subjects' THEN 8
                           WHEN 'grade_types' THEN 8
                           WHEN 'grading_periods' THEN 9
                           WHEN 'class_subjects' THEN 9
                           WHEN 'teacher_assignments' THEN 9
                           WHEN 'timetable_slots' THEN 9
                           WHEN 'grades' THEN 10
                           WHEN 'library_categories' THEN 11
                           WHEN 'library_books' THEN 12
                           WHEN 'library_readers' THEN 12
                           WHEN 'library_copies' THEN 13
                           WHEN 'library_loans' THEN 14
                           WHEN 'library_returns' THEN 15
                           WHEN 'library_penalties' THEN 15
                           WHEN 'library_reservations' THEN 15
                           ELSE 20
                         END)
                     ELSE
                       (CASE entity_type
                           WHEN 'schools' THEN 0
                           WHEN 'sections' THEN 1
                           WHEN 'levels' THEN 2
                           WHEN 'series' THEN 3
                           WHEN 'academic_years' THEN 1
                           WHEN 'classes' THEN 4
                           WHEN 'staff' THEN 4
                           WHEN 'students' THEN 5
                           WHEN 'enrollments' THEN 6
                           WHEN 'enrollment_history' THEN 7
                           WHEN 'fee_structures' THEN 8
                           WHEN 'payments' THEN 9
                           WHEN 'subjects' THEN 8
                           WHEN 'grade_types' THEN 8
                           WHEN 'grading_periods' THEN 9
                           WHEN 'class_subjects' THEN 9
                           WHEN 'teacher_assignments' THEN 9
                           WHEN 'timetable_slots' THEN 9
                           WHEN 'grades' THEN 10
                           WHEN 'library_categories' THEN 11
                           WHEN 'library_books' THEN 12
                           WHEN 'library_readers' THEN 12
                           WHEN 'library_copies' THEN 13
                           WHEN 'library_loans' THEN 14
                           WHEN 'library_returns' THEN 15
                           WHEN 'library_penalties' THEN 15
                           WHEN 'library_reservations' THEN 15
                           ELSE 20
                         END)
                   END ASC,
                   received_at ASC
                 LIMIT 200",
            ) {
                Ok(s) => s,
                Err(_) => return 1,
            };

            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            });

            match rows {
                Ok(iter) => iter.filter_map(Result::ok).collect(),
                Err(_) => return 1,
            }
        };

        if items.is_empty() {
            break;
        }

        let tx = match db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("[Inbox] Impossible d'ouvrir la transaction SQLite : {}", e);
                return 1;
            }
        };

        for (inbox_id, entity_type, entity_id, operation, payload_str, inbox_school_id) in items {
            let payload: Value = match serde_json::from_str(&payload_str) {
                Ok(v) => v,
                Err(e) => {
                    let _ = tx.execute(
                        "UPDATE sync_inbox SET status = 'FAILED', error_message = ?1 WHERE id = ?2",
                        rusqlite::params![format!("JSON invalide : {}", e), inbox_id],
                    );
                    failed += 1;
                    continue;
                }
            };

            // Résolution de conflit basée sur l'horodatage :
            // Si une mutation locale PENDING/SYNCING existe pour la même entité,
            // on compare les `updated_at` pour décider qui gagne.
            //   - Distant ≥ Local  → appliquer le distant (remote wins)
            //   - Local > Distant  → garder le local (local wins, APPLIED sans écriture)
            let conflict_winner =
                check_and_resolve_conflict(&tx, &entity_type, &entity_id, &payload);

            match conflict_winner {
                ConflictResolution::LocalWins => {
                    let _ = tx.execute(
                        "UPDATE sync_inbox SET status = 'APPLIED', applied_at = CURRENT_TIMESTAMP WHERE id = ?1",
                        rusqlite::params![inbox_id],
                    );
                    println!(
                        "[Inbox] LOCAL wins pour {}/{} — distant ignoré",
                        entity_type, entity_id
                    );
                    continue;
                }
                ConflictResolution::RemoteWins | ConflictResolution::NoConflict => {}
            }

            let target_school_id = payload
                .get("school_id")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or(inbox_school_id);

            // Appliquer l'upsert/delete dans SQLite
            let result = match operation.as_str() {
                "INSERT" | "UPDATE" => upsert_entity(&tx, &entity_type, &payload),
                "DELETE" => {
                    soft_delete_entity(&tx, &entity_type, &entity_id, target_school_id.as_deref())
                }
                other => Err(format!("Opération inbox non supportée : {}", other)),
            };

            match result {
                Ok(_) => {
                    if let Err(e) = tx.execute(
                        "UPDATE sync_inbox SET status = 'APPLIED', error_message = NULL, applied_at = CURRENT_TIMESTAMP WHERE id = ?1",
                        rusqlite::params![inbox_id],
                    ) {
                        eprintln!("[Inbox] Erreur mise à jour statut APPLIED ({}): {}", inbox_id, e);
                        failed += 1;
                    }
                }
                Err(e) => {
                    let _ = tx.execute(
                        "UPDATE sync_inbox SET status = 'FAILED', error_message = ?1 WHERE id = ?2",
                        rusqlite::params![e, inbox_id],
                    );
                    failed += 1;
                }
            }
        }

        if let Err(e) = tx.commit() {
            eprintln!("[Inbox] Erreur validation du lot de transactions SQLite : {}", e);
            return 1;
        }
    }
    failed
}

// ──────────────────────────────────────────────
// Résolution intelligente de conflit par horodatage
// ──────────────────────────────────────────────

#[derive(Debug)]
enum ConflictResolution {
    NoConflict, // Pas de mutation locale en cours
    LocalWins,  // Local plus récent → on garde le local
    RemoteWins, // Distant plus récent ou égal → on applique le distant
}

/// Compare l'horodatage de la mutation locale avec celui du payload distant.
/// Retourne la résolution appropriée sans intervention manuelle.
fn check_and_resolve_conflict(
    db: &Connection,
    entity_type: &str,
    entity_id: &str,
    remote_payload: &Value,
) -> ConflictResolution {
    // Récupérer la mutation locale la plus récente pour cette entité
    let local_ts: Option<String> = db
        .query_row(
            "SELECT MAX(created_at) FROM pending_mutations
         WHERE entity_type = ?1 AND entity_id = ?2 AND status IN ('PENDING', 'SYNCING')",
            rusqlite::params![entity_type, entity_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .unwrap_or(None);

    let local_ts = match local_ts {
        Some(ts) if !ts.is_empty() => ts,
        _ => return ConflictResolution::NoConflict, // Aucune mutation locale
    };

    // Extraire l'horodatage distant (updated_at ou created_at)
    let remote_ts = remote_payload
        .get("updated_at")
        .or_else(|| remote_payload.get("created_at"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    if remote_ts.is_empty() {
        // Pas d'horodatage distant → prudence, on garde le local
        return ConflictResolution::LocalWins;
    }

    // Comparaison lexicographique ISO-8601 (fonctionnel car format fixe)
    if local_ts.as_str() > remote_ts {
        ConflictResolution::LocalWins
    } else {
        ConflictResolution::RemoteWins
    }
}

// ──────────────────────────────────────────────
// Upsert d'une entité dans SQLite depuis un payload distant
// ──────────────────────────────────────────────

fn upsert_entity(db: &Connection, entity_type: &str, payload: &Value) -> Result<(), String> {
    let id = payload
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or("Champ 'id' manquant dans le payload.")?;

    match entity_type {
        "schools" => {
            let name = str_field(payload, "name")
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Champ 'name' manquant pour school".to_string())?;
            db.execute(
                "INSERT INTO schools (
                    id, name, short_name, logo_url, address, city, country,
                    phone_primary, phone_secondary, email, website, currency,
                    timezone, status, created_at, updated_at, stamp_url,
                    signature_url, ministry_name, head_title, head_name,
                    slogan, registration_number
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23)
                 ON CONFLICT(id) DO UPDATE SET
                    name                = excluded.name,
                    short_name          = COALESCE(excluded.short_name, schools.short_name),
                    logo_url            = COALESCE(excluded.logo_url, schools.logo_url),
                    address             = COALESCE(excluded.address, schools.address),
                    city                = COALESCE(excluded.city, schools.city),
                    country             = COALESCE(excluded.country, schools.country),
                    phone_primary       = COALESCE(excluded.phone_primary, schools.phone_primary),
                    phone_secondary     = COALESCE(excluded.phone_secondary, schools.phone_secondary),
                    email               = COALESCE(excluded.email, schools.email),
                    website             = COALESCE(excluded.website, schools.website),
                    currency            = COALESCE(excluded.currency, schools.currency),
                    timezone            = COALESCE(excluded.timezone, schools.timezone),
                    status              = excluded.status,
                    updated_at          = excluded.updated_at,
                    stamp_url           = COALESCE(excluded.stamp_url, schools.stamp_url),
                    signature_url       = COALESCE(excluded.signature_url, schools.signature_url),
                    ministry_name       = COALESCE(excluded.ministry_name, schools.ministry_name),
                    head_title          = COALESCE(excluded.head_title, schools.head_title),
                    head_name           = COALESCE(excluded.head_name, schools.head_name),
                    slogan              = COALESCE(excluded.slogan, schools.slogan),
                    registration_number = COALESCE(excluded.registration_number, schools.registration_number)",
                rusqlite::params![
                    id,
                    name,
                    str_field(payload, "short_name"),
                    str_field(payload, "logo_url"),
                    str_field(payload, "address"),
                    str_field(payload, "city"),
                    str_field(payload, "country"),
                    str_field(payload, "phone_primary"),
                    str_field(payload, "phone_secondary"),
                    str_field(payload, "email"),
                    str_field(payload, "website"),
                    str_field(payload, "currency"),
                    str_field(payload, "timezone"),
                    str_field(payload, "status").unwrap_or_else(|| "ACTIVE".to_string()),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                    str_field(payload, "stamp_url"),
                    str_field(payload, "signature_url"),
                    str_field(payload, "ministry_name"),
                    str_field(payload, "head_title"),
                    str_field(payload, "head_name"),
                    str_field(payload, "slogan"),
                    str_field(payload, "registration_number"),
                ],
            )
            .map_err(|e| format!("Erreur upsert schools/{}: {}", id, e))?;
        }
        "sections" => {
            let school_id = str_field(payload, "school_id")
                .ok_or_else(|| "Champ 'school_id' manquant pour section".to_string())?;
            let school_exists: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM schools WHERE id = ?1",
                    rusqlite::params![school_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if school_exists == 0 {
                return Err(format!(
                    "Isolation école violée : l'établissement '{}' n'existe pas localement",
                    school_id
                ));
            }

            // Ne jamais réassigner l'école d'une section existante
            let existing_school: Option<String> = db
                .query_row(
                    "SELECT school_id FROM sections WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(es) = existing_school {
                if es != school_id {
                    return Err(format!(
                        "Isolation école violée : l'entité 'sections/{}' appartient à l'école '{}' et ne peut être réassignée à '{}'",
                        id, es, school_id
                    ));
                }
            }

            db.execute(
                "INSERT INTO sections (id, school_id, name, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                     name       = excluded.name,
                     updated_at = excluded.updated_at",
                rusqlite::params![
                    id,
                    school_id,
                    str_field(payload, "name").unwrap_or_default(),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        "levels" => {
            let school_id = str_field(payload, "school_id")
                .ok_or_else(|| "Champ 'school_id' manquant pour level".to_string())?;
            let school_exists: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM schools WHERE id = ?1",
                    rusqlite::params![school_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if school_exists == 0 {
                return Err(format!(
                    "Isolation école violée : l'établissement '{}' n'existe pas localement",
                    school_id
                ));
            }

            // Ne jamais réassigner l'école d'un niveau existant
            let existing_school: Option<String> = db
                .query_row(
                    "SELECT school_id FROM levels WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(es) = existing_school {
                if es != school_id {
                    return Err(format!(
                        "Isolation école violée : l'entité 'levels/{}' appartient à l'école '{}' et ne peut être réassignée à '{}'",
                        id, es, school_id
                    ));
                }
            }

            let section_id = str_field(payload, "section_id")
                .ok_or_else(|| "Champ 'section_id' manquant pour level".to_string())?;

            // Parent section obligatoire et strictement de la même école
            let parent_school: String = db
                .query_row(
                    "SELECT school_id FROM sections WHERE id = ?1",
                    rusqlite::params![section_id],
                    |r| r.get(0),
                )
                .map_err(|_| {
                    format!(
                        "Intégrité référentielle violée : la section parente '{}' est introuvable localement pour le niveau '{}'",
                        section_id, id
                    )
                })?;
            if parent_school != school_id {
                return Err(format!(
                    "Violation d'intégrité : la section '{}' appartient à l'école '{}', pas à '{}'",
                    section_id, parent_school, school_id
                ));
            }

            db.execute(
                "INSERT INTO levels (id, school_id, section_id, name, level_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                     section_id  = excluded.section_id,
                     name        = excluded.name,
                     level_order = excluded.level_order,
                     updated_at  = excluded.updated_at",
                rusqlite::params![
                    id,
                    school_id,
                    section_id,
                    str_field(payload, "name").unwrap_or_default(),
                    int_field(payload, "level_order").unwrap_or(0),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        "series" => {
            let school_id = str_field(payload, "school_id")
                .ok_or_else(|| "Champ 'school_id' manquant pour series".to_string())?;
            let school_exists: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM schools WHERE id = ?1",
                    rusqlite::params![school_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if school_exists == 0 {
                return Err(format!(
                    "Isolation école violée : l'établissement '{}' n'existe pas localement",
                    school_id
                ));
            }

            // Ne jamais réassigner l'école d'une série existante
            let existing_school: Option<String> = db
                .query_row(
                    "SELECT school_id FROM series WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(es) = existing_school {
                if es != school_id {
                    return Err(format!(
                        "Isolation école violée : l'entité 'series/{}' appartient à l'école '{}' et ne peut être réassignée à '{}'",
                        id, es, school_id
                    ));
                }
            }

            let level_id = str_field(payload, "level_id")
                .ok_or_else(|| "Champ 'level_id' manquant pour series".to_string())?;

            // Parent level obligatoire et strictement de la même école
            let parent_school: String = db
                .query_row(
                    "SELECT school_id FROM levels WHERE id = ?1",
                    rusqlite::params![level_id],
                    |r| r.get(0),
                )
                .map_err(|_| {
                    format!(
                        "Intégrité référentielle violée : le niveau parent '{}' est introuvable localement pour la série '{}'",
                        level_id, id
                    )
                })?;
            if parent_school != school_id {
                return Err(format!(
                    "Violation d'intégrité : le niveau '{}' appartient à l'école '{}', pas à '{}'",
                    level_id, parent_school, school_id
                ));
            }

            db.execute(
                "INSERT INTO series (id, school_id, level_id, name, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(id) DO UPDATE SET
                     level_id   = excluded.level_id,
                     name       = excluded.name,
                     updated_at = excluded.updated_at",
                rusqlite::params![
                    id,
                    school_id,
                    level_id,
                    str_field(payload, "name").unwrap_or_default(),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        "academic_years" => {
            let school_id = str_field(payload, "school_id")
                .ok_or_else(|| "Champ 'school_id' manquant pour academic_year".to_string())?;
            let existing_school: Option<String> = db
                .query_row(
                    "SELECT school_id FROM academic_years WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(es) = existing_school {
                if es != school_id {
                    return Err(format!(
                        "Isolation école violée : l'année '{}' appartient à l'école '{}' et ne peut être réassignée à '{}'",
                        id, es, school_id
                    ));
                }
            }

            let status = str_field(payload, "status").unwrap_or_else(|| "PLANNED".to_string());
            let is_current = int_field(payload, "is_current")
                .map(|v| v != 0)
                .unwrap_or(false);

            // Pré-nettoyer les index uniques partiels de SQLite (`idx_single_active_year`,
            // `idx_single_planned_year`, `idx_single_current_year`) sur les AUTRES années
            // du même établissement avant l'upsert, sinon un changement d'année active sur
            // un autre poste bloquerait l'import entrant.
            if status == "ACTIVE" {
                db.execute(
                    "UPDATE academic_years SET status = 'CLOSED', is_current = 0, updated_at = CURRENT_TIMESTAMP
                     WHERE school_id = ?1 AND id != ?2 AND status = 'ACTIVE'",
                    rusqlite::params![school_id, id],
                )
                .map_err(|e| e.to_string())?;
            } else if status == "PLANNED" {
                db.execute(
                    "UPDATE academic_years SET status = 'CLOSED', updated_at = CURRENT_TIMESTAMP
                     WHERE school_id = ?1 AND id != ?2 AND status = 'PLANNED'",
                    rusqlite::params![school_id, id],
                )
                .map_err(|e| e.to_string())?;
            }
            if is_current {
                db.execute(
                    "UPDATE academic_years SET is_current = 0, updated_at = CURRENT_TIMESTAMP
                     WHERE school_id = ?1 AND id != ?2 AND is_current = 1",
                    rusqlite::params![school_id, id],
                )
                .map_err(|e| e.to_string())?;
            }

            let created_by = str_field(payload, "created_by").filter(|uid| {
                db.query_row(
                    "SELECT 1 FROM users WHERE id = ?1",
                    rusqlite::params![uid],
                    |_| Ok(()),
                )
                .is_ok()
            });

            db.execute(
                "INSERT INTO academic_years (id, school_id, name, start_date, end_date, status, is_current, closed_at, created_by, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
                 ON CONFLICT(id) DO UPDATE SET
                     name       = excluded.name,
                     start_date = excluded.start_date,
                     end_date   = excluded.end_date,
                     status     = excluded.status,
                     is_current = excluded.is_current,
                     closed_at  = excluded.closed_at,
                     updated_at = excluded.updated_at",
                rusqlite::params![
                    id,
                    school_id,
                    str_field(payload, "name").unwrap_or_default(),
                    str_field(payload, "start_date"),
                    str_field(payload, "end_date"),
                    status,
                    is_current,
                    str_field(payload, "closed_at"),
                    created_by,
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| format!("Erreur upsert academic_years/{}: {}", id, e))?;
        }
        "students" => {
            let school_id = str_field(payload, "school_id")
                .ok_or_else(|| "Champ 'school_id' manquant pour student".to_string())?;
            let existing_school: Option<String> = db
                .query_row(
                    "SELECT school_id FROM students WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(es) = existing_school {
                if es != school_id {
                    return Err(format!(
                        "Isolation école violée : l'élève '{}' appartient à l'école '{}' et ne peut être réassigné à '{}'",
                        id, es, school_id
                    ));
                }
            }

            db.execute(
                "INSERT INTO students (
                    id, school_id, first_name, last_name, birth_date, birth_place,
                    gender, photo_url, matricule, address, phone,
                    parent_name, parent_phone, parent_email, blood_type, medical_notes, created_at
                ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
                ON CONFLICT(id) DO UPDATE SET
                    first_name    = excluded.first_name,
                    last_name     = excluded.last_name,
                    birth_date    = excluded.birth_date,
                    birth_place   = excluded.birth_place,
                    gender        = excluded.gender,
                    photo_url     = excluded.photo_url,
                    matricule     = excluded.matricule,
                    address       = excluded.address,
                    phone         = excluded.phone,
                    parent_name   = excluded.parent_name,
                    parent_phone  = excluded.parent_phone,
                    parent_email  = excluded.parent_email,
                    blood_type    = excluded.blood_type,
                    medical_notes = excluded.medical_notes",
                rusqlite::params![
                    id,
                    school_id,
                    str_field(payload, "first_name").unwrap_or_default(),
                    str_field(payload, "last_name").unwrap_or_default(),
                    str_field(payload, "birth_date"),
                    str_field(payload, "birth_place"),
                    str_field(payload, "gender"),
                    str_field(payload, "photo_url"),
                    str_field(payload, "matricule"),
                    str_field(payload, "address"),
                    str_field(payload, "phone"),
                    str_field(payload, "parent_name"),
                    str_field(payload, "parent_phone"),
                    str_field(payload, "parent_email"),
                    str_field(payload, "blood_type"),
                    str_field(payload, "medical_notes"),
                    ts_field(payload, "created_at"),
                ],
            )
            .map_err(|e| format!("Erreur upsert students/{}: {}", id, e))?;
        }
        "enrollments" => {
            let school_id = str_field(payload, "school_id")
                .ok_or_else(|| "Champ 'school_id' manquant pour enrollment".to_string())?;
            let existing_school: Option<String> = db
                .query_row(
                    "SELECT school_id FROM enrollments WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(es) = existing_school {
                if es != school_id {
                    return Err(format!(
                        "Isolation école violée : l'inscription '{}' appartient à l'école '{}' et ne peut être réassignée à '{}'",
                        id, es, school_id
                    ));
                }
            }

            db.execute(
                "INSERT INTO enrollments (
                    id, school_id, academic_year_id, student_id, class_id,
                    enrollment_number, enrollment_date, enrollment_type, status,
                    previous_class_id, created_at, updated_at
                 )
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                 ON CONFLICT(id) DO UPDATE SET
                    academic_year_id  = excluded.academic_year_id,
                    student_id        = excluded.student_id,
                    class_id          = excluded.class_id,
                    enrollment_number = excluded.enrollment_number,
                    enrollment_date   = excluded.enrollment_date,
                    enrollment_type   = excluded.enrollment_type,
                    status            = excluded.status,
                    previous_class_id = excluded.previous_class_id,
                    updated_at        = excluded.updated_at",
                rusqlite::params![
                    id,
                    school_id,
                    str_field(payload, "academic_year_id"),
                    str_field(payload, "student_id"),
                    str_field(payload, "class_id"),
                    str_field(payload, "enrollment_number"),
                    str_field(payload, "enrollment_date"),
                    str_field(payload, "enrollment_type").unwrap_or_else(|| "NEW".to_string()),
                    str_field(payload, "status").unwrap_or_else(|| "ACTIVE".to_string()),
                    str_field(payload, "previous_class_id"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| format!("Erreur upsert enrollments/{}: {}", id, e))?;
        }
        "classes" => {
            let school_id = str_field(payload, "school_id")
                .ok_or_else(|| "Champ 'school_id' manquant pour class".to_string())?;
            let existing_school: Option<String> = db
                .query_row(
                    "SELECT school_id FROM classes WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(es) = existing_school {
                if es != school_id {
                    return Err(format!(
                        "Isolation école violée : la classe '{}' appartient à l'école '{}' et ne peut être réassignée à '{}'",
                        id, es, school_id
                    ));
                }
            }

            // `max_students` n'existe pas dans le schéma SQLite local :
            // l'inclure faisait échouer tout upsert de classe entrant.
            db.execute(
                "INSERT INTO classes (id, school_id, academic_year_id, name, level, level_id, series_id, created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
                 ON CONFLICT(id) DO UPDATE SET
                    academic_year_id = excluded.academic_year_id,
                    name             = excluded.name,
                    level            = excluded.level,
                    level_id         = excluded.level_id,
                    series_id        = excluded.series_id",
                rusqlite::params![
                    id,
                    school_id,
                    str_field(payload, "academic_year_id"),
                    str_field(payload, "name").unwrap_or_default(),
                    str_field(payload, "level"),
                    str_field(payload, "level_id"),
                    str_field(payload, "series_id"),
                    ts_field(payload, "created_at"),
                ],
            )
            .map_err(|e| format!("Erreur upsert classes/{}: {}", id, e))?;
        }
        "enrollment_history" => {
            db.execute(
                "INSERT INTO enrollment_history (id, enrollment_id, student_id, academic_year_id,
                     from_class_id, to_class_id, reason, changed_by, changed_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(id) DO UPDATE SET
                    from_class_id = excluded.from_class_id,
                    to_class_id   = excluded.to_class_id,
                    reason        = excluded.reason,
                    changed_at    = excluded.changed_at",
                rusqlite::params![
                    id,
                    str_field(payload, "enrollment_id"),
                    str_field(payload, "student_id"),
                    str_field(payload, "academic_year_id"),
                    str_field(payload, "from_class_id"),
                    str_field(payload, "to_class_id"),
                    str_field(payload, "reason").unwrap_or_default(),
                    str_field(payload, "changed_by"),
                    str_field(payload, "changed_at").unwrap_or_else(|| ts_field(payload, "updated_at")),
                ],
            )
            .map_err(|e| format!("Erreur upsert enrollment_history/{}: {}", id, e))?;
        }
        "fee_structures" => {
            let school_id = str_field(payload, "school_id")
                .ok_or_else(|| "Champ 'school_id' manquant pour fee_structure".to_string())?;
            let academic_year_id = str_field(payload, "academic_year_id")
                .ok_or_else(|| "Champ 'academic_year_id' manquant pour fee_structure".to_string())?;
            let existing_school: Option<String> = db
                .query_row(
                    "SELECT school_id FROM fee_structures WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(es) = existing_school {
                if es != school_id {
                    return Err(format!(
                        "Isolation école violée : le frais '{}' appartient à l'école '{}' et ne peut être réassigné à '{}'",
                        id, es, school_id
                    ));
                }
            }

            db.execute(
                "INSERT INTO fee_structures (
                    id, school_id, academic_year_id, name, amount, fee_type,
                    applies_to, class_id, level, due_date, is_mandatory,
                    created_at, updated_at
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
                 ON CONFLICT(id) DO UPDATE SET
                    academic_year_id = excluded.academic_year_id,
                    name             = excluded.name,
                    amount           = excluded.amount,
                    fee_type         = excluded.fee_type,
                    applies_to       = excluded.applies_to,
                    class_id         = excluded.class_id,
                    level            = excluded.level,
                    due_date         = excluded.due_date,
                    is_mandatory     = excluded.is_mandatory,
                    updated_at       = excluded.updated_at",
                rusqlite::params![
                    id,
                    school_id,
                    academic_year_id,
                    str_field(payload, "name").unwrap_or_default(),
                    int_field(payload, "amount").unwrap_or(0),
                    str_field(payload, "fee_type").unwrap_or_else(|| "SCOLARITE".to_string()),
                    str_field(payload, "applies_to").unwrap_or_else(|| "ALL".to_string()),
                    str_field(payload, "class_id"),
                    str_field(payload, "level"),
                    str_field(payload, "due_date"),
                    int_field(payload, "is_mandatory").unwrap_or(1),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| format!("Erreur upsert fee_structures/{}: {}", id, e))?;
        }
        "payments" => {
            let school_id = str_field(payload, "school_id")
                .ok_or_else(|| "Champ 'school_id' manquant pour payment".to_string())?;
            let academic_year_id = str_field(payload, "academic_year_id")
                .ok_or_else(|| "Champ 'academic_year_id' manquant pour payment".to_string())?;
            let enrollment_id = str_field(payload, "enrollment_id")
                .ok_or_else(|| "Champ 'enrollment_id' manquant pour payment".to_string())?;
            let student_id = str_field(payload, "student_id")
                .ok_or_else(|| "Champ 'student_id' manquant pour payment".to_string())?;
            let existing_school: Option<String> = db
                .query_row(
                    "SELECT school_id FROM payments WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some(es) = existing_school {
                if es != school_id {
                    return Err(format!(
                        "Isolation école violée : le paiement '{}' appartient à l'école '{}' et ne peut être réassigné à '{}'",
                        id, es, school_id
                    ));
                }
            }

            db.execute(
                "INSERT INTO payments (
                    id, school_id, academic_year_id, enrollment_id, student_id,
                    fee_structure_id, amount, payment_date, payment_method, reference,
                    receipt_number, notes, recorded_by, status, cancelled_at,
                    cancel_reason, created_at, updated_at
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)
                 ON CONFLICT(id) DO UPDATE SET
                    academic_year_id = excluded.academic_year_id,
                    enrollment_id    = excluded.enrollment_id,
                    student_id       = excluded.student_id,
                    fee_structure_id = excluded.fee_structure_id,
                    amount           = excluded.amount,
                    payment_date     = excluded.payment_date,
                    payment_method   = excluded.payment_method,
                    reference        = excluded.reference,
                    receipt_number   = excluded.receipt_number,
                    notes            = excluded.notes,
                    recorded_by      = excluded.recorded_by,
                    status           = excluded.status,
                    cancelled_at     = excluded.cancelled_at,
                    cancel_reason    = excluded.cancel_reason,
                    updated_at       = excluded.updated_at",
                rusqlite::params![
                    id,
                    school_id,
                    academic_year_id,
                    enrollment_id,
                    student_id,
                    str_field(payload, "fee_structure_id"),
                    int_field(payload, "amount").unwrap_or(0),
                    str_field(payload, "payment_date").unwrap_or_else(now_iso),
                    str_field(payload, "payment_method").unwrap_or_else(|| "ESPECES".to_string()),
                    str_field(payload, "reference"),
                    str_field(payload, "receipt_number").unwrap_or_default(),
                    str_field(payload, "notes"),
                    str_field(payload, "recorded_by").unwrap_or_else(|| "system".to_string()),
                    str_field(payload, "status").unwrap_or_else(|| "VALID".to_string()),
                    str_field(payload, "cancelled_at"),
                    str_field(payload, "cancel_reason"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| format!("Erreur upsert payments/{}: {}", id, e))?;
        }
        "library_categories" => {
            db.execute(
                "INSERT INTO library_categories (id, school_id, name, code, description, color, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
                 ON CONFLICT(id) DO UPDATE SET
                     name        = excluded.name,
                     code        = excluded.code,
                     description = excluded.description,
                     color       = excluded.color",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "name").unwrap_or_default(),
                    str_field(payload, "code"),
                    str_field(payload, "description"),
                    str_field(payload, "color"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "library_books" => {
            db.execute(
                "INSERT INTO library_books (id, school_id, category_id, isbn, title, author, publisher,
                     publication_year, language, edition, pages, description, shelf_location,
                     is_reference, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
                 ON CONFLICT(id) DO UPDATE SET
                     category_id      = excluded.category_id,
                     isbn             = excluded.isbn,
                     title            = excluded.title,
                     author           = excluded.author,
                     publisher        = excluded.publisher,
                     publication_year = excluded.publication_year,
                     language         = excluded.language,
                     edition          = excluded.edition,
                     pages            = excluded.pages,
                     description      = excluded.description,
                     shelf_location   = excluded.shelf_location,
                     is_reference     = excluded.is_reference,
                     updated_at       = excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "category_id"),
                    str_field(payload, "isbn"),
                    str_field(payload, "title").unwrap_or_default(),
                    str_field(payload, "author"),
                    str_field(payload, "publisher"),
                    int_field(payload, "publication_year"),
                    str_field(payload, "language"),
                    str_field(payload, "edition"),
                    int_field(payload, "pages"),
                    str_field(payload, "description"),
                    str_field(payload, "shelf_location"),
                    int_field(payload, "is_reference").unwrap_or(0),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "library_readers" => {
            db.execute(
                "INSERT INTO library_readers (id, school_id, reader_type, student_id, staff_id, full_name,
                     email, phone, card_number, class_name, max_loans, status, registered_at,
                     expires_at, notes, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
                 ON CONFLICT(id) DO UPDATE SET
                     reader_type   = excluded.reader_type,
                     full_name     = excluded.full_name,
                     email         = excluded.email,
                     phone         = excluded.phone,
                     card_number   = excluded.card_number,
                     class_name    = excluded.class_name,
                     max_loans     = excluded.max_loans,
                     status        = excluded.status,
                     registered_at = excluded.registered_at,
                     expires_at    = excluded.expires_at,
                     notes         = excluded.notes",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "reader_type").unwrap_or_else(|| "ELEVE".to_string()),
                    str_field(payload, "student_id"),
                    str_field(payload, "staff_id"),
                    str_field(payload, "full_name").unwrap_or_default(),
                    str_field(payload, "email"),
                    str_field(payload, "phone"),
                    str_field(payload, "card_number").unwrap_or_default(),
                    str_field(payload, "class_name"),
                    int_field(payload, "max_loans").unwrap_or(3),
                    str_field(payload, "status").unwrap_or_else(|| "ACTIF".to_string()),
                    str_field(payload, "registered_at"),
                    str_field(payload, "expires_at"),
                    str_field(payload, "notes"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "library_copies" => {
            db.execute(
                "INSERT INTO library_copies (id, school_id, book_id, inventory_code, barcode, status,
                     condition, acquisition_date, acquisition_source, price, location, notes,
                     created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
                 ON CONFLICT(id) DO UPDATE SET
                     inventory_code     = excluded.inventory_code,
                     barcode            = excluded.barcode,
                     status             = excluded.status,
                     condition          = excluded.condition,
                     acquisition_date   = excluded.acquisition_date,
                     acquisition_source = excluded.acquisition_source,
                     price              = excluded.price,
                     location           = excluded.location,
                     notes              = excluded.notes",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "book_id"),
                    str_field(payload, "inventory_code").unwrap_or_default(),
                    str_field(payload, "barcode"),
                    str_field(payload, "status").unwrap_or_else(|| "DISPONIBLE".to_string()),
                    str_field(payload, "condition"),
                    str_field(payload, "acquisition_date"),
                    str_field(payload, "acquisition_source"),
                    num_field(payload, "price"),
                    str_field(payload, "location"),
                    str_field(payload, "notes"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "library_loans" => {
            db.execute(
                "INSERT INTO library_loans (id, school_id, copy_id, reader_id, book_id, loan_date,
                     due_date, returned_at, status, loan_condition, notes, created_by,
                     created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
                 ON CONFLICT(id) DO UPDATE SET
                     due_date       = excluded.due_date,
                     returned_at    = excluded.returned_at,
                     status         = excluded.status,
                     loan_condition = excluded.loan_condition,
                     notes          = excluded.notes",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "copy_id"),
                    str_field(payload, "reader_id"),
                    str_field(payload, "book_id"),
                    ts_field(payload, "loan_date"),
                    ts_field(payload, "due_date"),
                    str_field(payload, "returned_at"),
                    str_field(payload, "status").unwrap_or_else(|| "EN_COURS".to_string()),
                    str_field(payload, "loan_condition"),
                    str_field(payload, "notes"),
                    str_field(payload, "created_by"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        "library_returns" => {
            db.execute(
                "INSERT INTO library_returns (id, school_id, loan_id, copy_id, reader_id, returned_at,
                     loan_condition, late_days, fine_amount, remarks, handled_by, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
                 ON CONFLICT(id) DO UPDATE SET
                     returned_at    = excluded.returned_at,
                     loan_condition = excluded.loan_condition,
                     late_days      = excluded.late_days,
                     fine_amount    = excluded.fine_amount,
                     remarks        = excluded.remarks",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "loan_id"),
                    str_field(payload, "copy_id"),
                    str_field(payload, "reader_id"),
                    ts_field(payload, "returned_at"),
                    str_field(payload, "loan_condition"),
                    int_field(payload, "late_days").unwrap_or(0),
                    num_field(payload, "fine_amount").unwrap_or(0.0),
                    str_field(payload, "remarks"),
                    str_field(payload, "handled_by"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "library_penalties" => {
            db.execute(
                "INSERT INTO library_penalties (id, school_id, reader_id, loan_id, penalty_type, amount,
                     days_late, description, status, paid_at, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                 ON CONFLICT(id) DO UPDATE SET
                     penalty_type = excluded.penalty_type,
                     amount       = excluded.amount,
                     days_late    = excluded.days_late,
                     description  = excluded.description,
                     status       = excluded.status,
                     paid_at      = excluded.paid_at,
                     updated_at   = excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "reader_id"),
                    str_field(payload, "loan_id"),
                    str_field(payload, "penalty_type")
                        .or_else(|| str_field(payload, "type"))
                        .unwrap_or_else(|| "RETARD".to_string()),
                    num_field(payload, "amount").unwrap_or(0.0),
                    int_field(payload, "days_late").unwrap_or(0),
                    str_field(payload, "description").or_else(|| str_field(payload, "notes")),
                    str_field(payload, "status").unwrap_or_else(|| "EN_ATTENTE".to_string()),
                    str_field(payload, "paid_at"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "library_reservations" => {
            db.execute(
                "INSERT INTO library_reservations (id, school_id, book_id, reader_id, reserved_at,
                     available_at, expires_at, status, queue_position, notified_at, fulfilled_at,
                     loan_id, notes, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)
                 ON CONFLICT(id) DO UPDATE SET
                     reserved_at    = excluded.reserved_at,
                     available_at   = excluded.available_at,
                     expires_at     = excluded.expires_at,
                     status         = excluded.status,
                     queue_position = excluded.queue_position,
                     notified_at    = excluded.notified_at,
                     fulfilled_at   = excluded.fulfilled_at,
                     loan_id        = excluded.loan_id,
                     notes          = excluded.notes,
                     updated_at     = excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "book_id"),
                    str_field(payload, "reader_id"),
                    ts_field(payload, "reserved_at"),
                    str_field(payload, "available_at"),
                    str_field(payload, "expires_at").or_else(|| str_field(payload, "expiry_date")),
                    str_field(payload, "status").unwrap_or_else(|| "EN_ATTENTE".to_string()),
                    int_field(payload, "queue_position").unwrap_or(1),
                    str_field(payload, "notified_at"),
                    str_field(payload, "fulfilled_at"),
                    str_field(payload, "loan_id"),
                    str_field(payload, "notes"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        "staff" => {
            db.execute(
                "INSERT INTO staff (id,school_id,matricule,nom,prenoms,sexe,date_naissance,lieu_naissance,nationalite,photo_url,situation_matrimoniale,nombre_enfants,telephone_principal,telephone_secondaire,email,adresse,region,prefecture,commune,quartier,urgence_nom,urgence_telephone,type_personnel,fonction,statut_professionnel,matricule_professionnel,categorie,grade,classe_grade,echelon,indice,diplome_academique,diplome_professionnel,specialite,date_recrutement,date_entree_fonction_pub,etablissement,annee_scolaire_id,fonction_etablissement,decision_affectation_num,date_affectation,date_prise_service,date_arrivee_region,date_arrivee_etablissement,ancien_etablissement,service_direction,matiere_principale,matieres_secondaires,classes_principales,volume_horaire_hebdo,est_prof_principal,est_responsable_classe,heures_prevues,heures_effectuees,statut_administratif,date_debut_conge,date_fin_conge,date_disponibilite,date_mutation,date_suspension,date_retraite,date_depart,motif_depart,observations,est_actif,created_by,updated_by,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36,?37,?38,?39,?40,?41,?42,?43,?44,?45,?46,?47,?48,?49,?50,?51,?52,?53,?54,?55,?56,?57,?58,?59,?60,?61,?62,?63,?64,?65,?66,?67,?68,?69) ON CONFLICT(id) DO UPDATE SET school_id=excluded.school_id,matricule=excluded.matricule,nom=excluded.nom,prenoms=excluded.prenoms,sexe=excluded.sexe,date_naissance=excluded.date_naissance,lieu_naissance=excluded.lieu_naissance,nationalite=excluded.nationalite,photo_url=excluded.photo_url,situation_matrimoniale=excluded.situation_matrimoniale,nombre_enfants=excluded.nombre_enfants,telephone_principal=excluded.telephone_principal,telephone_secondaire=excluded.telephone_secondaire,email=excluded.email,adresse=excluded.adresse,region=excluded.region,prefecture=excluded.prefecture,commune=excluded.commune,quartier=excluded.quartier,urgence_nom=excluded.urgence_nom,urgence_telephone=excluded.urgence_telephone,type_personnel=excluded.type_personnel,fonction=excluded.fonction,statut_professionnel=excluded.statut_professionnel,matricule_professionnel=excluded.matricule_professionnel,categorie=excluded.categorie,grade=excluded.grade,classe_grade=excluded.classe_grade,echelon=excluded.echelon,indice=excluded.indice,diplome_academique=excluded.diplome_academique,diplome_professionnel=excluded.diplome_professionnel,specialite=excluded.specialite,date_recrutement=excluded.date_recrutement,date_entree_fonction_pub=excluded.date_entree_fonction_pub,etablissement=excluded.etablissement,annee_scolaire_id=excluded.annee_scolaire_id,fonction_etablissement=excluded.fonction_etablissement,decision_affectation_num=excluded.decision_affectation_num,date_affectation=excluded.date_affectation,date_prise_service=excluded.date_prise_service,date_arrivee_region=excluded.date_arrivee_region,date_arrivee_etablissement=excluded.date_arrivee_etablissement,ancien_etablissement=excluded.ancien_etablissement,service_direction=excluded.service_direction,matiere_principale=excluded.matiere_principale,matieres_secondaires=excluded.matieres_secondaires,classes_principales=excluded.classes_principales,volume_horaire_hebdo=excluded.volume_horaire_hebdo,est_prof_principal=excluded.est_prof_principal,est_responsable_classe=excluded.est_responsable_classe,heures_prevues=excluded.heures_prevues,heures_effectuees=excluded.heures_effectuees,statut_administratif=excluded.statut_administratif,date_debut_conge=excluded.date_debut_conge,date_fin_conge=excluded.date_fin_conge,date_disponibilite=excluded.date_disponibilite,date_mutation=excluded.date_mutation,date_suspension=excluded.date_suspension,date_retraite=excluded.date_retraite,date_depart=excluded.date_depart,motif_depart=excluded.motif_depart,observations=excluded.observations,est_actif=excluded.est_actif,created_by=excluded.created_by,updated_by=excluded.updated_by,created_at=excluded.created_at,updated_at=excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload,"school_id"),
                    str_field(payload,"matricule"),
                    str_field(payload,"nom").unwrap_or_default(),
                    str_field(payload,"prenoms").unwrap_or_default(),
                    str_field(payload,"sexe"),
                    str_field(payload,"date_naissance"),
                    str_field(payload,"lieu_naissance"),
                    str_field(payload,"nationalite"),
                    str_field(payload,"photo_url"),
                    str_field(payload,"situation_matrimoniale"),
                    int_field(payload,"nombre_enfants"),
                    str_field(payload,"telephone_principal"),
                    str_field(payload,"telephone_secondaire"),
                    str_field(payload,"email"),
                    str_field(payload,"adresse"),
                    str_field(payload,"region"),
                    str_field(payload,"prefecture"),
                    str_field(payload,"commune"),
                    str_field(payload,"quartier"),
                    str_field(payload,"urgence_nom"),
                    str_field(payload,"urgence_telephone"),
                    str_field(payload,"type_personnel"),
                    str_field(payload,"fonction"),
                    str_field(payload,"statut_professionnel"),
                    str_field(payload,"matricule_professionnel"),
                    str_field(payload,"categorie"),
                    str_field(payload,"grade"),
                    str_field(payload,"classe_grade"),
                    str_field(payload,"echelon"),
                    int_field(payload,"indice"),
                    str_field(payload,"diplome_academique"),
                    str_field(payload,"diplome_professionnel"),
                    str_field(payload,"specialite"),
                    str_field(payload,"date_recrutement"),
                    str_field(payload,"date_entree_fonction_pub"),
                    str_field(payload,"etablissement"),
                    str_field(payload,"annee_scolaire_id"),
                    str_field(payload,"fonction_etablissement"),
                    str_field(payload,"decision_affectation_num"),
                    str_field(payload,"date_affectation"),
                    str_field(payload,"date_prise_service"),
                    str_field(payload,"date_arrivee_region"),
                    str_field(payload,"date_arrivee_etablissement"),
                    str_field(payload,"ancien_etablissement"),
                    str_field(payload,"service_direction"),
                    str_field(payload,"matiere_principale"),
                    str_field(payload,"matieres_secondaires"),
                    str_field(payload,"classes_principales"),
                    num_field(payload,"volume_horaire_hebdo"),
                    int_field(payload,"est_prof_principal").unwrap_or(0),
                    int_field(payload,"est_responsable_classe").unwrap_or(0),
                    num_field(payload,"heures_prevues"),
                    num_field(payload,"heures_effectuees"),
                    str_field(payload,"statut_administratif").unwrap_or_else(|| "Actif".to_string()),
                    str_field(payload,"date_debut_conge"),
                    str_field(payload,"date_fin_conge"),
                    str_field(payload,"date_disponibilite"),
                    str_field(payload,"date_mutation"),
                    str_field(payload,"date_suspension"),
                    str_field(payload,"date_retraite"),
                    str_field(payload,"date_depart"),
                    str_field(payload,"motif_depart"),
                    str_field(payload,"observations"),
                    int_field(payload,"est_actif").unwrap_or(1),
                    str_field(payload,"created_by"),
                    str_field(payload,"updated_by"),
                    ts_field(payload,"created_at"),
                    ts_field(payload,"updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }

        "subjects" => {
            db.execute(
                "INSERT INTO subjects (id, school_id, name, code, color, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO UPDATE SET name=excluded.name, code=excluded.code, color=excluded.color, updated_at=excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "name").unwrap_or_default(),
                    str_field(payload, "code").unwrap_or_default(),
                    str_field(payload, "color"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "grade_types" => {
            db.execute(
                "INSERT INTO grade_types (id, school_id, name, max_score, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET name=excluded.name, max_score=excluded.max_score, updated_at=excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "name").unwrap_or_default(),
                    num_field(payload, "max_score").unwrap_or(20.0),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "grading_periods" => {
            db.execute(
                "INSERT INTO grading_periods (id, school_id, academic_year_id, class_id, name, period_order, start_date, end_date, is_active, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11) ON CONFLICT(id) DO UPDATE SET class_id=excluded.class_id, name=excluded.name, period_order=excluded.period_order, start_date=excluded.start_date, end_date=excluded.end_date, is_active=excluded.is_active, updated_at=excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "academic_year_id"),
                    str_field(payload, "class_id"),
                    str_field(payload, "name").unwrap_or_default(),
                    int_field(payload, "period_order").unwrap_or(1),
                    str_field(payload, "start_date"),
                    str_field(payload, "end_date"),
                    int_field(payload, "is_active").unwrap_or(0),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }

        "class_subjects" => {
            db.execute(
                "INSERT INTO class_subjects (id, school_id, academic_year_id, class_id, subject_id, teacher_id, coefficient, weekly_hours, subject_type, is_mandatory, order_index, color_icon, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14) ON CONFLICT(id) DO UPDATE SET teacher_id=excluded.teacher_id, coefficient=excluded.coefficient, weekly_hours=excluded.weekly_hours, subject_type=excluded.subject_type, is_mandatory=excluded.is_mandatory, order_index=excluded.order_index, color_icon=excluded.color_icon, updated_at=excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "academic_year_id"),
                    str_field(payload, "class_id"),
                    str_field(payload, "subject_id"),
                    str_field(payload, "teacher_id"),
                    num_field(payload, "coefficient").unwrap_or(1.0),
                    num_field(payload, "weekly_hours"),
                    str_field(payload, "subject_type"),
                    int_field(payload, "is_mandatory").unwrap_or(1),
                    int_field(payload, "order_index").unwrap_or(0),
                    str_field(payload, "color_icon"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "teacher_assignments" => {
            db.execute(
                "INSERT INTO teacher_assignments (id, school_id, academic_year_id, teacher_id, class_subject_id, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(id) DO UPDATE SET teacher_id=excluded.teacher_id, class_subject_id=excluded.class_subject_id, updated_at=excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "academic_year_id"),
                    str_field(payload, "teacher_id").unwrap_or_default(),
                    str_field(payload, "class_subject_id"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "grades" => {
            let is_absent = int_field(payload, "is_absent")
                .map(|v| v != 0)
                .unwrap_or(false);
            let score = crate::commands::normalized_grade_score(
                num_field(payload, "score").unwrap_or(0.0),
                is_absent,
            );
            db.execute(
                "INSERT INTO grades (id, school_id, academic_year_id, enrollment_id, student_id, class_subject_id, grading_period_id, grade_type_id, score, max_score, evaluation_date, notes, recorded_by, is_absent, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16) ON CONFLICT(id) DO UPDATE SET score=excluded.score, max_score=excluded.max_score, evaluation_date=excluded.evaluation_date, notes=excluded.notes, is_absent=excluded.is_absent, updated_at=excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    str_field(payload, "academic_year_id"),
                    str_field(payload, "enrollment_id"),
                    str_field(payload, "student_id"),
                    str_field(payload, "class_subject_id"),
                    str_field(payload, "grading_period_id"),
                    str_field(payload, "grade_type_id"),
                    score,
                    num_field(payload, "max_score").unwrap_or(20.0),
                    str_field(payload, "evaluation_date"),
                    str_field(payload, "notes"),
                    str_field(payload, "recorded_by").unwrap_or_default(),
                    is_absent as i64,
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            ).map_err(|e| e.to_string())?;
        }
        "timetable_slots" => {
            let academic_year_id = str_field(payload, "academic_year_id");
            let class_id = str_field(payload, "class_id");
            let day_of_week = int_field(payload, "day_of_week").unwrap_or(1);
            let slot_index = int_field(payload, "slot_index").unwrap_or(0);
            // Si un créneau identique existe déjà avec un autre ID local, on supprime
            // l'ancien enregistrement afin de conserver l'ID distant canonique.
            db.execute(
                "DELETE FROM timetable_slots
                 WHERE academic_year_id = ?1 AND class_id = ?2
                   AND day_of_week = ?3 AND slot_index = ?4
                   AND id <> ?5",
                rusqlite::params![academic_year_id, class_id, day_of_week, slot_index, id],
            )
            .map_err(|e| e.to_string())?;
            db.execute(
                "INSERT INTO timetable_slots (id, school_id, academic_year_id, class_id, day_of_week, slot_index, subject_id, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(id) DO UPDATE SET
                   class_id=excluded.class_id,
                   day_of_week=excluded.day_of_week,
                   slot_index=excluded.slot_index,
                   subject_id=excluded.subject_id,
                   updated_at=excluded.updated_at",
                rusqlite::params![
                    id,
                    str_field(payload, "school_id"),
                    academic_year_id,
                    class_id,
                    day_of_week,
                    slot_index,
                    str_field(payload, "subject_id"),
                    ts_field(payload, "created_at"),
                    ts_field(payload, "updated_at"),
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        other => {
            return Err(format!("Table '{}' non supportée pour l'upsert.", other));
        }
    }

    Ok(())
}

fn soft_delete_entity(
    db: &Connection,
    entity_type: &str,
    entity_id: &str,
    target_school_id: Option<&str>,
) -> Result<(), String> {
    let table = entity_type;

    // Déterminer et valider l'école d'appartenance de l'entité locale
    // Les tables principales ont toutes une colonne school_id (sauf enrollment_history)
    let actual_school: Option<String> = if entity_type == "enrollment_history" {
        None
    } else {
        db.query_row(
            &format!("SELECT school_id FROM {} WHERE id = ?1", table),
            rusqlite::params![entity_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
    };

    let school_id = match actual_school {
        Some(sch) => {
            // Un contexte d'établissement fiable est requis pour supprimer une entité existante
            match target_school_id {
                Some(target) if !target.trim().is_empty() => {
                    if target != sch.as_str() {
                        return Err(format!(
                            "Isolation école violée : tentative de suppression de l'entité '{}/{}' appartenant à l'école '{}' avec le contexte '{}'",
                            entity_type, entity_id, sch, target
                        ));
                    }
                }
                _ => {
                    return Err(format!(
                        "Contexte d'établissement manquant ou invalide pour la suppression de '{}/{}'",
                        entity_type, entity_id
                    ));
                }
            }
            Some(sch)
        }
        None => {
            if entity_type != "enrollment_history" {
                // Idempotence : l'entité n'existe déjà plus localement
                println!(
                    "[Inbox] ✓ DELETE {}/{} déjà absent (idempotent).",
                    entity_type, entity_id
                );
                return Ok(());
            }
            None
        }
    };

    let sch_ref = school_id.as_deref();

    // Supprimer les dépendances d'abord selon le type d'entité, en restreignant à l'école validée
    match entity_type {
        "series" => {
            if let Some(sch) = sch_ref {
                db.execute(
                    "UPDATE classes SET series_id = NULL WHERE series_id = ?1 AND school_id = ?2",
                    rusqlite::params![entity_id, sch],
                )
                .map_err(|e| e.to_string())?;
            } else {
                db.execute(
                    "UPDATE classes SET series_id = NULL WHERE series_id = ?1",
                    rusqlite::params![entity_id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        "levels" => {
            if let Some(sch) = sch_ref {
                db.execute(
                    "UPDATE classes SET series_id = NULL WHERE series_id IN (
                        SELECT id FROM series WHERE level_id = ?1 AND school_id = ?2
                    ) AND school_id = ?2",
                    rusqlite::params![entity_id, sch],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "UPDATE classes SET level_id = NULL WHERE level_id = ?1 AND school_id = ?2",
                    rusqlite::params![entity_id, sch],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "DELETE FROM series WHERE level_id = ?1 AND school_id = ?2",
                    rusqlite::params![entity_id, sch],
                )
                .map_err(|e| e.to_string())?;
            } else {
                db.execute(
                    "UPDATE classes SET series_id = NULL WHERE series_id IN (SELECT id FROM series WHERE level_id = ?1)",
                    rusqlite::params![entity_id],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "UPDATE classes SET level_id = NULL WHERE level_id = ?1",
                    rusqlite::params![entity_id],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "DELETE FROM series WHERE level_id = ?1",
                    rusqlite::params![entity_id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        "sections" => {
            if let Some(sch) = sch_ref {
                db.execute(
                    "UPDATE classes SET series_id = NULL WHERE series_id IN (
                        SELECT s.id FROM series s JOIN levels l ON s.level_id = l.id WHERE l.section_id = ?1 AND l.school_id = ?2
                    ) AND school_id = ?2",
                    rusqlite::params![entity_id, sch],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "UPDATE classes SET level_id = NULL WHERE level_id IN (
                        SELECT id FROM levels WHERE section_id = ?1 AND school_id = ?2
                    ) AND school_id = ?2",
                    rusqlite::params![entity_id, sch],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "DELETE FROM series WHERE level_id IN (
                        SELECT id FROM levels WHERE section_id = ?1 AND school_id = ?2
                    ) AND school_id = ?2",
                    rusqlite::params![entity_id, sch],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "DELETE FROM levels WHERE section_id = ?1 AND school_id = ?2",
                    rusqlite::params![entity_id, sch],
                )
                .map_err(|e| e.to_string())?;
            } else {
                db.execute(
                    "UPDATE classes SET series_id = NULL WHERE series_id IN (
                        SELECT s.id FROM series s JOIN levels l ON s.level_id = l.id WHERE l.section_id = ?1
                    )",
                    rusqlite::params![entity_id],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "UPDATE classes SET level_id = NULL WHERE level_id IN (
                        SELECT id FROM levels WHERE section_id = ?1
                    )",
                    rusqlite::params![entity_id],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "DELETE FROM series WHERE level_id IN (
                        SELECT id FROM levels WHERE section_id = ?1
                    )",
                    rusqlite::params![entity_id],
                )
                .map_err(|e| e.to_string())?;
                db.execute(
                    "DELETE FROM levels WHERE section_id = ?1",
                    rusqlite::params![entity_id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        "academic_years" => {
            db.execute(
                "DELETE FROM timetable_slots WHERE academic_year_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
            db.execute(
                "DELETE FROM enrollment_history WHERE academic_year_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
            db.execute(
                "DELETE FROM enrollments WHERE academic_year_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
            db.execute(
                "DELETE FROM classes WHERE academic_year_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
        }
        "classes" => {
            db.execute(
                "DELETE FROM timetable_slots WHERE class_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
            db.execute(
                "UPDATE enrollments SET class_id = NULL WHERE class_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
        }
        "enrollments" => {
            db.execute(
                "DELETE FROM enrollment_history WHERE enrollment_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
        }
        "fee_structures" => {
            // Les paiements liés ne sont pas supprimés automatiquement
        }
        "subjects" => {
            db.execute("DELETE FROM grades WHERE class_subject_id IN (SELECT id FROM class_subjects WHERE subject_id = ?1)", rusqlite::params![entity_id]).map_err(|e| e.to_string())?;
            db.execute("DELETE FROM teacher_assignments WHERE class_subject_id IN (SELECT id FROM class_subjects WHERE subject_id = ?1)", rusqlite::params![entity_id]).map_err(|e| e.to_string())?;
            db.execute(
                "DELETE FROM class_subjects WHERE subject_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
        }
        "grade_types" => {
            db.execute(
                "DELETE FROM grades WHERE grade_type_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
        }
        "grading_periods" => {
            db.execute(
                "DELETE FROM grades WHERE grading_period_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
        }
        "class_subjects" => {
            db.execute(
                "DELETE FROM teacher_assignments WHERE class_subject_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
            db.execute(
                "DELETE FROM grades WHERE class_subject_id = ?1",
                rusqlite::params![entity_id],
            )
            .map_err(|e| e.to_string())?;
        }
        "staff" => {
            // Pas de suppression en cascade côté client; l'isolation est garantie par school_id
        }

        _ => {}
    }

    // Supprimer l'entité elle-même
    if let Some(sch) = sch_ref {
        let sql = format!("DELETE FROM {} WHERE id = ?1 AND school_id = ?2", table);
        db.execute(&sql, rusqlite::params![entity_id, sch])
            .map_err(|e| format!("Erreur DELETE {}/{}: {}", entity_type, entity_id, e))?;
    } else {
        let sql = format!("DELETE FROM {} WHERE id = ?1", table);
        db.execute(&sql, rusqlite::params![entity_id])
            .map_err(|e| format!("Erreur DELETE {}/{}: {}", entity_type, entity_id, e))?;
    }

    println!("[Inbox] ✓ DELETE {}/{} appliqué.", entity_type, entity_id);
    Ok(())
}

// ──────────────────────────────────────────────
// Helpers SQLite
// ──────────────────────────────────────────────

fn load_pending_mutations(
    db_path: &PathBuf,
) -> Result<Vec<(String, String, String, String, i64, Option<String>)>, String> {
    let db = Connection::open(db_path).map_err(|e| e.to_string())?;
    // Les parents (année scolaire, classe) doivent partir avant leurs enfants
    // (élève, inscription), sinon PostgreSQL rejette l'enfant sur la clé étrangère.
    let mut stmt = db
        .prepare(
            "SELECT id, entity_type, operation, payload, COALESCE(attempt_count, 0), school_id
         FROM pending_mutations
          WHERE status = 'PENDING'
            AND COALESCE(attempt_count, 0) < 5
            AND (
                last_attempt_at IS NULL
                OR (julianday('now') - julianday(last_attempt_at)) * 86400.0 >=
                    CASE COALESCE(attempt_count, 0)
                        WHEN 0 THEN 0
                        WHEN 1 THEN 0
                        WHEN 2 THEN 5
                        WHEN 3 THEN 15
                        WHEN 4 THEN 30
                        ELSE 60
                    END
            )
         ORDER BY
           -- Pour les INSERT/UPSERT : parents d'abord (school → enrollments)
           -- Pour les DELETE : enfants d'abord (enrollments → school)
            CASE WHEN operation = 'DELETE' THEN
              CASE entity_type
                WHEN 'enrollment_history' THEN 0
                WHEN 'library_returns' THEN 0
                WHEN 'library_penalties' THEN 0
                WHEN 'library_reservations' THEN 0
                WHEN 'grades' THEN 0
                WHEN 'timetable_slots' THEN 0
                WHEN 'teacher_assignments' THEN 0
                WHEN 'class_subjects' THEN 1
                WHEN 'grading_periods' THEN 1
                WHEN 'grade_types' THEN 2
                WHEN 'subjects' THEN 2
                WHEN 'staff' THEN 4
                WHEN 'enrollments' THEN 1
                WHEN 'payments' THEN 1
                WHEN 'library_loans' THEN 2
                WHEN 'fee_structures' THEN 2
                WHEN 'library_copies' THEN 3
                WHEN 'library_readers' THEN 3
                WHEN 'students' THEN 4
                WHEN 'classes' THEN 4
                WHEN 'series' THEN 5
                WHEN 'levels' THEN 6
                WHEN 'sections' THEN 7
                WHEN 'library_books' THEN 5
                WHEN 'academic_years' THEN 7
                WHEN 'library_categories' THEN 7
                WHEN 'schools' THEN 9
                WHEN 'school' THEN 9
                ELSE 8
              END
            ELSE
              CASE entity_type
                WHEN 'schools' THEN 0
                WHEN 'school' THEN 0
                WHEN 'sections' THEN 1
                WHEN 'levels' THEN 2
                WHEN 'series' THEN 3
                WHEN 'academic_years' THEN 1
                WHEN 'classes' THEN 4
                WHEN 'staff' THEN 4
                WHEN 'students' THEN 5
                WHEN 'enrollments' THEN 6
                WHEN 'enrollment_history' THEN 7
                WHEN 'fee_structures' THEN 8
                WHEN 'payments' THEN 9
                WHEN 'subjects' THEN 8
                WHEN 'grade_types' THEN 8
                WHEN 'grading_periods' THEN 9
                WHEN 'class_subjects' THEN 9
                WHEN 'teacher_assignments' THEN 9
                WHEN 'timetable_slots' THEN 9
                WHEN 'grades' THEN 10
                WHEN 'library_categories' THEN 11
                WHEN 'library_books' THEN 12
                WHEN 'library_readers' THEN 12
                WHEN 'library_copies' THEN 13
                WHEN 'library_loans' THEN 14
                WHEN 'library_returns' THEN 15
                WHEN 'library_penalties' THEN 15
                WHEN 'library_reservations' THEN 15
                ELSE 8
              END
            END,
           created_at ASC
         LIMIT 200",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    Ok(rows.filter_map(Result::ok).collect())
}

fn mark_mutation(db_path: &PathBuf, id: &str, status: &str, error: Option<&str>) {
    if let Ok(db) = Connection::open(db_path) {
        let synced_at = if status == "SYNCED" {
            Some("CURRENT_TIMESTAMP")
        } else {
            None
        };
        let _ = db.execute(
            "UPDATE pending_mutations SET status = ?1, last_error = ?2, synced_at = CASE WHEN ?3 = 1 THEN CURRENT_TIMESTAMP ELSE synced_at END WHERE id = ?4",
            rusqlite::params![status, error, synced_at.is_some() as i32, id],
        );
    }
}

fn mark_mutation_error(db_path: &PathBuf, id: &str, error: &str) {
    if let Ok(db) = Connection::open(db_path) {
        let _ = db.execute(
            "UPDATE pending_mutations SET last_error = ?1, last_attempt_at = CURRENT_TIMESTAMP WHERE id = ?2",
            rusqlite::params![error, id],
        );
    }
}

fn mark_mutation_exhausted(db_path: &PathBuf, id: &str, fallback_error: &str) {
    if let Ok(db) = Connection::open(db_path) {
        let _ = db.execute(
            "UPDATE pending_mutations
             SET status = 'FAILED',
                 last_error = COALESCE(NULLIF(TRIM(last_error), ''), ?1),
                 last_attempt_at = CURRENT_TIMESTAMP
             WHERE id = ?2",
            rusqlite::params![fallback_error, id],
        );
    }
}

fn increment_attempt(db_path: &PathBuf, id: &str) {
    if let Ok(db) = Connection::open(db_path) {
        let _ = db.execute(
            "UPDATE pending_mutations SET attempt_count = COALESCE(attempt_count, 0) + 1, last_attempt_at = CURRENT_TIMESTAMP WHERE id = ?1",
            rusqlite::params![id],
        );
    }
}

fn decrement_attempt(db_path: &PathBuf, id: &str) {
    if let Ok(db) = Connection::open(db_path) {
        let _ = db.execute(
            "UPDATE pending_mutations SET attempt_count = MAX(0, COALESCE(attempt_count, 1) - 1) WHERE id = ?1",
            rusqlite::params![id],
        );
    }
}

/// Enregistre un lot d'enregistrements entrants dans sync_inbox au sein d'une transaction unique.
/// Propage toute erreur SQLite/JSON sans jamais faire passer un lot échoué pour réussi.
fn store_inbox_items_result(
    db_path: &PathBuf,
    entity_type: &str,
    rows: &[Value],
) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut db = Connection::open(db_path)
        .map_err(|e| format!("Impossible d'ouvrir SQLite pour sync_inbox ({}): {}", entity_type, e))?;
    // `sync_inbox` est une file de réception temporaire (avant `apply_inbox_items`) :
    // l'établissement ou le parent peut être dans le même lot entrant, donc on ne bloque pas
    // l'insertion dans l'inbox avant l'ordonnancement FK par `apply_inbox_items`.
    let _ = db.execute("PRAGMA foreign_keys = OFF;", []);

    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Impossible d'ouvrir la transaction sync_inbox ({}): {}", entity_type, e))?;

    for row in rows {
        store_inbox_item_conn(&tx, entity_type, row)?;
    }

    tx.commit()
        .map_err(|e| format!("Échec COMMIT sync_inbox ({}): {}", entity_type, e))?;

    Ok(())
}

/// Conservé pour compatibilité des tests existants.
#[allow(dead_code)]
fn store_inbox_items(db_path: &PathBuf, entity_type: &str, rows: &[Value]) -> bool {
    if let Err(e) = store_inbox_items_result(db_path, entity_type, rows) {
        eprintln!("[Inbox] {}", e);
        false
    } else {
        true
    }
}

fn store_inbox_item_conn(db: &Connection, entity_type: &str, row: &Value) -> Result<(), String> {
    let entity_id = row
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Enregistrement entrant '{}' sans champ 'id' valide", entity_type))?
        .to_string();

    let mut school_id = row
        .get("school_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if school_id.is_none() && (entity_type == "schools" || entity_type == "school") {
        school_id = Some(entity_id.clone());
    }
    if school_id.is_none() && entity_type == "enrollment_history" {
        if let Some(eid) = row.get("enrollment_id").and_then(|v| v.as_str()) {
            school_id = db
                .query_row(
                    "SELECT school_id FROM enrollments WHERE id = ?1",
                    rusqlite::params![eid],
                    |r| r.get::<_, String>(0),
                )
                .ok();
        }
    }
    let resolved_school_id = school_id.unwrap_or_default();

    let payload = serde_json::to_string(row).map_err(|e| {
        format!(
            "Sérialisation JSON impossible pour sync_inbox ({}/{}): {}",
            entity_type, entity_id, e
        )
    })?;
    let remote_id = entity_id.clone();

    // Idempotence : si une ligne PENDING ou FAILED existe déjà pour cette entité,
    // actualiser son payload et la remettre en PENDING sans créer de doublon.
    let existing_id: Option<String> = db
        .query_row(
            "SELECT id FROM sync_inbox
             WHERE remote_id = ?1 AND entity_type = ?2 AND status IN ('PENDING', 'FAILED')
             ORDER BY received_at DESC LIMIT 1",
            rusqlite::params![remote_id, entity_type],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Lecture sync_inbox ({}/{}): {}", entity_type, remote_id, e))?;

    if let Some(eid) = existing_id {
        db.execute(
            "UPDATE sync_inbox
             SET school_id = CASE WHEN ?1 != '' THEN ?1 ELSE school_id END,
                 operation = 'UPDATE',
                 payload = ?2,
                 status = 'PENDING',
                 error_message = NULL,
                 received_at = CURRENT_TIMESTAMP
             WHERE id = ?3",
            rusqlite::params![resolved_school_id, payload, eid],
        )
        .map_err(|e| format!("Mise à jour sync_inbox ({}/{}): {}", entity_type, remote_id, e))?;
        return Ok(());
    }

    let id = uuid::Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO sync_inbox (id, remote_id, school_id, entity_type, entity_id, operation, payload)
         VALUES (?1, ?2, ?3, ?4, ?5, 'UPDATE', ?6)",
        rusqlite::params![id, remote_id, resolved_school_id, entity_type, entity_id, payload],
    )
    .map_err(|e| format!("Insertion sync_inbox ({}/{}): {}", entity_type, remote_id, e))?;

    Ok(())
}

#[allow(dead_code)]
fn store_inbox_item(db_path: &PathBuf, entity_type: &str, row: &Value) {
    let _ = store_inbox_items(db_path, entity_type, std::slice::from_ref(row));
}

/// Garantit qu'une ligne d'état existe avant toute lecture ou écriture.
/// Sans cette ligne, tous les `UPDATE sync_state` sont des no-ops : le statut
/// retombait sur "IDLE", `last_sync_at` restait nul et `last_error` jamais
/// renseigné — le bouton « Synchroniser » n'affichait donc jamais rien.
fn ensure_sync_state(db_path: &PathBuf) {
    let Ok(db) = Connection::open(db_path) else {
        return;
    };

    let exists: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sync_state WHERE id = ?1",
            rusqlite::params![SYNC_STATE_ID],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if exists > 0 {
        return;
    }

    let school_id: String = db
        .query_row(
            "SELECT id FROM schools ORDER BY created_at ASC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap_or_else(|_| "school-1".to_string());
    let device_id: String = db
        .query_row(
            "SELECT id FROM devices ORDER BY last_seen_at DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap_or_else(|_| SYNC_STATE_ID.to_string());

    let _ = db.execute(
        "INSERT OR REPLACE INTO sync_state (id, school_id, device_id, engine_status)
         VALUES (?1, ?2, ?3, 'IDLE')",
        rusqlite::params![SYNC_STATE_ID, school_id, device_id],
    );
}

fn update_engine_status(db_path: &PathBuf, status: &str, error: Option<&str>) {
    if let Ok(db) = Connection::open(db_path) {
        let _ = db.execute(
            "UPDATE sync_state SET engine_status = ?1, last_error = ?2,
                    last_error_at = CASE WHEN ?2 IS NULL THEN NULL ELSE CURRENT_TIMESTAMP END,
                    updated_at = CURRENT_TIMESTAMP
             WHERE id = ?3",
            rusqlite::params![status, error, SYNC_STATE_ID],
        );
    }
}

fn update_last_sync_timestamp(db_path: &PathBuf) {
    if let Ok(db) = Connection::open(db_path) {
        let _ = db.execute(
            "UPDATE sync_state SET last_sync_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP
             WHERE id = ?1",
            rusqlite::params![SYNC_STATE_ID],
        );
    }
}

pub(crate) fn load_inbound_cursor(db_path: &PathBuf) -> Option<String> {
    let school_id = resolve_sync_school_id(db_path);
    load_inbound_cursor_for_school(db_path, school_id.as_deref())
}

pub(crate) fn load_inbound_cursor_for_school(
    db_path: &PathBuf,
    school_id: Option<&str>,
) -> Option<String> {
    let db = Connection::open(db_path).ok()?;
    if let Some(sid) = school_id {
        // Strictement isolé par établissement : on lit uniquement la ligne dédiée `sync-<sid>`
        // (et jamais `SYNC_STATE_ID` global), afin qu'aucune école n'hérite du curseur d'une autre.
        return db
            .query_row(
                "SELECT inbound_cursor FROM sync_state
                 WHERE school_id = ?1 AND id != ?2 AND inbound_cursor IS NOT NULL
                 ORDER BY last_inbound_at DESC LIMIT 1",
                rusqlite::params![sid, SYNC_STATE_ID],
                |row| row.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten();
    }

    db.query_row(
        "SELECT inbound_cursor FROM sync_state WHERE id = ?1",
        rusqlite::params![SYNC_STATE_ID],
        |row| row.get(0),
    )
    .ok()
    .flatten()
}

pub(crate) fn save_inbound_cursor(db_path: &PathBuf, cursor: &str) {
    let school_id = resolve_sync_school_id(db_path);
    save_inbound_cursor_for_school(db_path, school_id.as_deref(), cursor);
}

pub(crate) fn save_inbound_cursor_for_school(
    db_path: &PathBuf,
    school_id: Option<&str>,
    cursor: &str,
) {
    if let Ok(db) = Connection::open(db_path) {
        if let Some(sid) = school_id {
            let state_id = format!("sync-{}", sid);
            let _ = db.execute(
                "INSERT INTO sync_state (id, school_id, device_id, inbound_cursor, last_inbound_at, updated_at, engine_status)
                 VALUES (?1, ?2, ?1, ?3, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 'IDLE')
                 ON CONFLICT(school_id, device_id) DO UPDATE SET
                    inbound_cursor  = excluded.inbound_cursor,
                    last_inbound_at = CURRENT_TIMESTAMP,
                    updated_at      = CURRENT_TIMESTAMP",
                rusqlite::params![state_id, sid, cursor],
            );
        } else {
            let _ = db.execute(
                "UPDATE sync_state SET inbound_cursor = ?1, last_inbound_at = CURRENT_TIMESTAMP,
                        updated_at = CURRENT_TIMESTAMP
                 WHERE id = ?2",
                rusqlite::params![cursor, SYNC_STATE_ID],
            );
        }
    }
}

pub fn reset_inbound_cursor(db_path: &PathBuf, school_id: Option<&str>) -> Result<(), String> {
    let db = Connection::open(db_path).map_err(|e| e.to_string())?;
    if let Some(sid) = school_id {
        let _ = db.execute(
            "UPDATE sync_state SET inbound_cursor = NULL, last_inbound_at = NULL, updated_at = CURRENT_TIMESTAMP
             WHERE school_id = ?1",
            rusqlite::params![sid],
        );
        let state_id = format!("sync-{}", sid);
        let _ = db.execute(
            "UPDATE sync_state SET inbound_cursor = NULL, last_inbound_at = NULL, updated_at = CURRENT_TIMESTAMP
             WHERE id = ?1",
            rusqlite::params![state_id],
        );
    } else {
        let _ = db.execute(
            "UPDATE sync_state SET inbound_cursor = NULL, last_inbound_at = NULL, updated_at = CURRENT_TIMESTAMP",
            [],
        );
    }
    println!("[Sync] Curseur entrant réinitialisé pour resynchronisation complète.");
    Ok(())
}

/// Remet à zéro le compteur de tentatives des mutations définitivement
/// échouées. Appelé au début d'une synchronisation manuelle : l'utilisateur
/// demande explicitement de rejouer la file, donc on ne le laisse pas bloqué
/// indéfiniment par la limite de 5 tentatives.
fn reset_exhausted_mutations(db_path: &PathBuf) -> usize {
    let Ok(db) = Connection::open(db_path) else {
        return 0;
    };
    let count = db
        .execute(
            "UPDATE pending_mutations
             SET status = 'PENDING', attempt_count = 0, last_error = NULL, last_attempt_at = NULL
             WHERE status = 'FAILED'
                OR (status = 'PENDING' AND COALESCE(attempt_count, 0) >= 5)",
            [],
        )
        .unwrap_or(0);
    if count > 0 {
        println!("[Outbox] {} mutation(s) remise(s) en file.", count);
    }
    count
}

/// Remet immédiatement en file une mutation ciblée (`FAILED`, `PENDING` ou `SYNCING` bloqué).
pub fn retry_single_mutation_internal(db_path: &PathBuf, mutation_id: &str) -> Result<bool, String> {
    ensure_sync_state(db_path);
    let db = Connection::open(db_path).map_err(|e| e.to_string())?;
    let changed = db
        .execute(
            "UPDATE pending_mutations
             SET status = 'PENDING', attempt_count = 0, last_error = NULL, last_attempt_at = NULL
             WHERE id = ?1 AND status IN ('FAILED', 'PENDING', 'SYNCING')",
            rusqlite::params![mutation_id],
        )
        .map_err(|e| e.to_string())?;
    Ok(changed > 0)
}

/// Dépendances parentales réelles (clés étrangères) d'une entité dans Supabase.
/// Contrairement au rang linéaire `DEPENDENCY_ORDER`, ce graphe évite qu'un échec
/// sur une table sans lien FK (ex: `staff` ou `students`) ne bloque indéfiniment
/// une table indépendante (ex: `fee_structures`, `subjects`, `classes`).
fn entity_parents(entity_type: &str) -> &'static [&'static str] {
    match entity_type {
        "schools" | "school" => &[],
        "sections" => &["schools"],
        "levels" => &["schools", "sections"],
        "series" => &["schools", "levels"],
        "academic_years" => &["schools"],
        "classes" => &["schools", "academic_years", "levels", "series"],
        "staff" => &["schools", "academic_years"],
        "students" => &["schools"],
        "enrollments" => &["schools", "academic_years", "students", "classes"],
        "enrollment_history" => &["enrollments", "classes", "academic_years", "students"],
        "fee_structures" => &["schools", "academic_years", "classes"],
        "payments" => &["schools", "academic_years", "enrollments", "students", "fee_structures"],
        "subjects" => &["schools"],
        "grade_types" => &["schools"],
        "grading_periods" => &["schools", "academic_years", "classes"],
        "class_subjects" => &["schools", "academic_years", "classes", "subjects", "staff"],
        "teacher_assignments" => &["schools", "academic_years", "staff", "class_subjects"],
        "timetable_slots" => &["schools", "academic_years", "classes", "subjects"],
        "grades" => &[
            "schools",
            "academic_years",
            "enrollments",
            "students",
            "class_subjects",
            "grading_periods",
            "grade_types",
        ],
        "library_categories" => &["schools"],
        "library_books" => &["schools", "library_categories"],
        "library_readers" => &["schools", "students", "staff"],
        "library_copies" => &["schools", "library_books"],
        "library_loans" => &["schools", "library_copies", "library_readers", "library_books"],
        "library_returns" => &["schools", "library_loans", "library_copies", "library_readers"],
        "library_penalties" => &["schools", "library_readers", "library_loans"],
        "library_reservations" => &["schools", "library_books", "library_readers", "library_loans"],
        _ => &[],
    }
}

/// Empêche d'envoyer une mutation enfant alors qu'une mutation parente FK est
/// encore en attente, en cours ou en échec : l'envoi de l'enfant échouerait sur
/// la clé étrangère, alors que les entités sans relation FK restent indépendantes.
/// Lorsque `school_id` est précisé, les mutations des autres écoles ne bloquent
/// pas la progression de l'école concernée.
fn blocking_parents(db_path: &PathBuf, entity_type: &str, school_id: Option<&str>) -> Vec<String> {
    let parents = entity_parents(entity_type);
    if parents.is_empty() {
        return Vec::new();
    }
    let Ok(db) = Connection::open(db_path) else {
        return Vec::new();
    };

    let sql = match school_id {
        Some(_) => {
            "SELECT DISTINCT entity_type FROM pending_mutations
             WHERE status IN ('PENDING', 'SYNCING', 'FAILED')
               AND entity_type != ?1
               AND school_id = ?2"
        }
        None => {
            "SELECT DISTINCT entity_type FROM pending_mutations
             WHERE status IN ('PENDING', 'SYNCING', 'FAILED')
               AND entity_type != ?1"
        }
    };

    let mut stmt = match db.prepare(sql) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };

    let rows: Result<Vec<String>, _> = match school_id {
        Some(sid) => {
            let map = stmt.query_map(rusqlite::params![entity_type, sid], |row| {
                row.get::<_, String>(0)
            });
            match map {
                Ok(r) => r.collect(),
                Err(_) => return Vec::new(),
            }
        }
        None => {
            let map = stmt.query_map(rusqlite::params![entity_type], |row| {
                row.get::<_, String>(0)
            });
            match map {
                Ok(r) => r.collect(),
                Err(_) => return Vec::new(),
            }
        }
    };

    let Ok(types) = rows else {
        return Vec::new();
    };

    types
        .into_iter()
        .filter(|t| parents.contains(&t.as_str()))
        .collect()
}

fn str_field<'a>(payload: &'a Value, key: &str) -> Option<String> {
    payload
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

/// Champ numérique du payload (accepte un entier JSON comme un flottant).
fn num_field(payload: &Value, key: &str) -> Option<f64> {
    payload.get(key).and_then(|v| v.as_f64())
}

/// Champ entier du payload (accepte aussi les booléens true -> 1, false -> 0 renvoyés par PostgreSQL).
fn int_field(payload: &Value, key: &str) -> Option<i64> {
    payload.get(key).and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_f64().map(|f| f as i64))
            .or_else(|| v.as_bool().map(|b| if b { 1 } else { 0 }))
    })
}

/// Champ booléen du payload (PostgreSQL renvoie true/false).
#[allow(dead_code)]
fn bool_field(payload: &Value, key: &str) -> bool {
    payload.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Horodatage du payload, ou l'instant présent si absent.
fn ts_field(payload: &Value, key: &str) -> String {
    str_field(payload, key).unwrap_or_else(now_iso)
}

/// Horodatage ISO courant.
fn now_iso() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    format_iso(secs)
}

/// Convertit un nombre de jours depuis l'époque Unix en date civile
/// (algorithme de Howard Hinnant). Évite d'ajouter chrono au binaire.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as i64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (y + i64::from(m <= 2), m, d)
}

/// Horodatage ISO 8601 UTC, format attendu par le filtre PostgREST
/// `updated_at=gt.<cursor>`. L'ancienne version renvoyait des secondes epoch,
/// ce qui produisait une requête invalide dès que le curseur était persisté.
fn format_iso(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Curseur de synchronisation entrante, reculée de `LAG_SECONDS` pour ne pas
/// rater les lignes écrites dans la même seconde que le curseur (l'horloge
/// locale n'est pas garantie alignée sur celle de Supabase).
const CURSOR_LAG_SECONDS: i64 = 5;

fn inbound_cursor() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    format_iso(secs - CURSOR_LAG_SECONDS)
}

/// Résume les mutations restées en échec ou en attente après un cycle, avec la cause la plus
/// parlante. Alimente `last_error` pour que l'interface remonte fidèlement l'état réel.
fn residual_failure_summary(db_path: &PathBuf) -> Option<String> {
    let db = Connection::open(db_path).ok()?;

    let inbox_pending: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sync_inbox WHERE status = 'PENDING'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if inbox_pending > 0 {
        return Some(format!(
            "{} changement(s) reçu(s) en attente d'application dans la base locale.",
            inbox_pending
        ));
    }

    let inbox_failed: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sync_inbox WHERE status = 'FAILED'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if inbox_failed > 0 {
        let top_inbox_error: Option<String> = db
            .query_row(
                "SELECT error_message FROM sync_inbox
                 WHERE status = 'FAILED' AND error_message IS NOT NULL
                 GROUP BY error_message ORDER BY COUNT(*) DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .ok();
        return match top_inbox_error {
            Some(err) => Some(format!(
                "{} changement(s) reçus en échec d'application locale — {}",
                inbox_failed,
                err.chars().take(240).collect::<String>()
            )),
            None => Some(format!(
                "{} changement(s) reçus n'ont pas pu être appliqués dans la base locale.",
                inbox_failed
            )),
        };
    }

    let failed: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM pending_mutations WHERE status = 'FAILED'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if failed == 0 {
        return None;
    }

    let top_error: Option<String> = db
        .query_row(
            "SELECT last_error FROM pending_mutations
             WHERE status = 'FAILED' AND last_error IS NOT NULL
             GROUP BY last_error ORDER BY COUNT(*) DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .ok();

    match top_error {
        Some(e) if e.len() > 300 => Some(format!(
            "{} mutation(s) en échec — {}…",
            failed,
            e.chars().take(300).collect::<String>()
        )),
        Some(e) => Some(format!("{} mutation(s) en échec — {}", failed, e)),
        None => Some(format!(
            "{} mutation(s) en échec après épuisement des tentatives. Utilisez « Réessayer ».",
            failed
        )),
    }
}

// ──────────────────────────────────────────────
// Commandes Tauri exposées à l'interface React
// ──────────────────────────────────────────────

/// Remet en file les mutations définitivement échouées, sans effectuer de
/// synchronisation. Appelé par le bouton « Réessayer ».
pub fn retry_failed_mutations_internal(db_path: &PathBuf) -> Result<usize, String> {
    ensure_sync_state(db_path);
    Ok(reset_exhausted_mutations(db_path))
}

/// Synchronisation manuelle déclenchée par le bouton utilisateur
pub async fn run_manual_sync(db_path: PathBuf) -> Result<SyncStatus, String> {
    let (supabase_url, supabase_anon_key) = get_supabase_config()?;

    if supabase_url.is_empty() || supabase_anon_key.is_empty() {
        return Err("Configuration Supabase absente. Vérifiez le fichier .env.".to_string());
    }

    // Empêcher strictement deux cycles simultanés (ex: auto vs manuel vs reconnexion).
    // Si un cycle est déjà en cours, on ne lance pas un second cycle concurrent et on renvoie le statut courant.
    let _guard = match SYNC_RUN_MUTEX.try_lock() {
        Ok(guard) => guard,
        Err(_) => {
            println!("[Sync] Un cycle de synchronisation est déjà en cours d'exécution. Déclenchement manuel ignoré, statut courant retourné.");
            return get_sync_status_internal(&db_path);
        }
    };

    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    // L'utilisateur demande explicitement de rejouer la file : on débloque les
    // mutations qui avaient atteint la limite de 5 tentatives.
    ensure_sync_state(&db_path);
    reset_exhausted_mutations(&db_path);

    // Utiliser le JWT utilisateur courant pour que RLS s'applique correctement.
    let access_token = current_sync_access_token();
    execute_sync_cycle_locked(
        &db_path,
        &client,
        &supabase_url,
        &supabase_anon_key,
        access_token.as_deref(),
    )
    .await;

    get_sync_status_internal(&db_path)
}

/// Lecture de l'état du moteur pour l'affichage dans l'interface
pub fn get_sync_status_internal(db_path: &PathBuf) -> Result<SyncStatus, String> {
    ensure_sync_state(db_path);
    let db = Connection::open(db_path).map_err(|e| e.to_string())?;

    let pending_count: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM pending_mutations WHERE status = 'PENDING'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    let failed_count: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM pending_mutations WHERE status = 'FAILED'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    let conflict_count: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sync_inbox WHERE status = 'CONFLICT'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    let inbox_pending: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sync_inbox WHERE status = 'PENDING'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    let (engine_status, last_sync_at, last_error): (String, Option<String>, Option<String>) = db
        .query_row(
            "SELECT engine_status, last_sync_at, last_error FROM sync_state WHERE id = ?1",
            rusqlite::params![SYNC_STATE_ID],
            |row| {
                Ok((
                    row.get::<_, String>(0)
                        .unwrap_or_else(|_| "IDLE".to_string()),
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .unwrap_or_else(|_| ("IDLE".to_string(), None, None));

    Ok(SyncStatus {
        // L'état n'est connu qu'à la suite d'un cycle : avant le premier cycle
        // on ne peut pas affirmer que Supabase est joignable, on ne déclare donc
        // pas la connexion unavailable.
        is_online: engine_status != "OFFLINE",
        engine_status,
        last_sync_at,
        pending_count,
        failed_count,
        conflict_count,
        inbox_pending,
        last_error,
    })
}

/// Récupérer la liste des mutations en attente (pour l'affichage)
pub fn get_pending_mutations_internal(db_path: &PathBuf) -> Result<Vec<PendingMutation>, String> {
    let db = Connection::open(db_path).map_err(|e| e.to_string())?;
    let mut stmt = db
        .prepare(
            "SELECT id, school_id, entity_type, entity_id, operation, status,
                COALESCE(attempt_count, 0), created_at, last_error
         FROM pending_mutations
         WHERE status IN ('PENDING', 'FAILED', 'SYNCING')
         ORDER BY
            CASE status WHEN 'FAILED' THEN 0 WHEN 'SYNCING' THEN 1 ELSE 2 END ASC,
            created_at ASC
         LIMIT 200",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            Ok(PendingMutation {
                id: row.get(0)?,
                school_id: row.get(1)?,
                entity_type: row.get(2)?,
                entity_id: row.get(3)?,
                operation: row.get(4)?,
                status: row.get(5)?,
                attempt_count: row.get(6)?,
                created_at: row.get(7)?,
                last_error: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(rows.filter_map(Result::ok).collect())
}

/// Récupérer les conflits nécessitant une résolution manuelle
pub fn get_conflicts_internal(db_path: &PathBuf) -> Result<Vec<InboxConflict>, String> {
    let db = Connection::open(db_path).map_err(|e| e.to_string())?;
    let mut stmt = db
        .prepare(
            "SELECT id, entity_type, entity_id, operation, conflict_data, payload, received_at
         FROM sync_inbox
         WHERE status = 'CONFLICT'
         ORDER BY received_at ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            let payload_str: String = row.get(5)?;
            let remote_data: Value = serde_json::from_str(&payload_str).unwrap_or(Value::Null);
            let conflict_str: Option<String> = row.get(4)?;
            let local_data: Option<Value> = conflict_str
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok());

            Ok(InboxConflict {
                id: row.get(0)?,
                entity_type: row.get(1)?,
                entity_id: row.get(2)?,
                operation: row.get(3)?,
                local_data,
                remote_data,
                received_at: row.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(rows.filter_map(Result::ok).collect())
}

/// Résolution manuelle d'un conflit
/// `choice` : "LOCAL" (garder local) ou "REMOTE" (appliquer distant)
pub fn resolve_conflict_internal(
    db_path: &PathBuf,
    inbox_id: &str,
    choice: &str,
) -> Result<(), String> {
    let db = Connection::open(db_path).map_err(|e| e.to_string())?;

    match choice {
        "REMOTE" => {
            // Récupérer le payload et l'appliquer
            let (entity_type, payload_str): (String, String) = db
                .query_row(
                    "SELECT entity_type, payload FROM sync_inbox WHERE id = ?1",
                    rusqlite::params![inbox_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(|_| "Conflit introuvable.".to_string())?;

            let payload: Value = serde_json::from_str(&payload_str)
                .map_err(|e| format!("Payload invalide : {}", e))?;

            upsert_entity(&db, &entity_type, &payload)?;

            db.execute(
                "UPDATE sync_inbox SET status = 'APPLIED', applied_at = CURRENT_TIMESTAMP WHERE id = ?1",
                rusqlite::params![inbox_id],
            ).map_err(|e| e.to_string())?;
        }
        "LOCAL" => {
            // Garder la version locale → on marque le conflit comme ignoré
            db.execute(
                "UPDATE sync_inbox SET status = 'SKIPPED' WHERE id = ?1",
                rusqlite::params![inbox_id],
            )
            .map_err(|e| e.to_string())?;
        }
        _ => return Err("Choix invalide. Utilisez 'LOCAL' ou 'REMOTE'.".to_string()),
    }

    Ok(())
}

/// Remettre tous les conflits en PENDING pour retraitement
/// (la nouvelle logique basée sur l'horodatage les résoudra automatiquement)
pub fn purge_all_conflicts_internal(db_path: &PathBuf) -> Result<usize, String> {
    let db = Connection::open(db_path).map_err(|e| e.to_string())?;
    // On remet en PENDING plutôt que de supprimer : la nouvelle logique
    // check_and_resolve_conflict comparera les horodatages et appliquera
    // automatiquement la bonne version (LOCAL ou REMOTE) sans intervention.
    let reset = db
        .execute(
            "UPDATE sync_inbox SET status = 'PENDING' WHERE status = 'CONFLICT'",
            [],
        )
        .map_err(|e| e.to_string())?;
    println!(
        "[Sync] {} conflit(s) remis en PENDING pour retraitement automatique",
        reset
    );
    Ok(reset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;
    use tokio::runtime::Runtime;

    struct TempTestDir(PathBuf);
    impl Drop for TempTestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn setup_test_db() -> (TempTestDir, PathBuf) {
        let temp_dir =
            std::env::temp_dir().join(format!("orion_test_sync_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("test.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            crate::db::run_migrations(&conn).unwrap();
            let _ = conn.execute(
                "INSERT OR IGNORE INTO schools (id, name) VALUES ('school-1', 'School 1')",
                [],
            );
            let _ = conn.execute("INSERT OR IGNORE INTO schools (id, name) VALUES ('school-sync-1', 'School Sync 1')", []);
            let _ = conn.execute("INSERT OR IGNORE INTO schools (id, name) VALUES ('school-sync-1000', 'School Sync 1000')", []);
            let _ = conn.execute(
                "INSERT OR IGNORE INTO schools (id, name) VALUES ('school-idem', 'School Idem')",
                [],
            );
            let _ = conn.execute(
                "INSERT OR IGNORE INTO schools (id, name) VALUES ('school-fail', 'School Fail')",
                [],
            );
            let _ = conn.execute("INSERT OR IGNORE INTO academic_years (id, school_id, name) VALUES ('ay-1', 'school-sync-1', '2025-2026')", []);
            let _ = conn.execute("INSERT OR IGNORE INTO academic_years (id, school_id, name) VALUES ('ay-1000', 'school-sync-1000', '2025-2026')", []);
            let _ = conn.execute("INSERT OR IGNORE INTO academic_years (id, school_id, name) VALUES ('ay-idem', 'school-idem', '2025-2026')", []);
        }
        ensure_sync_state(&db_path);
        (TempTestDir(temp_dir), db_path)
    }

    fn spawn_mock_server<F>(handler: F) -> (String, Arc<AtomicBool>, thread::JoinHandle<()>)
    where
        F: Fn(&str) -> (u16, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("Failed to bind TCP listener");
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();
        let handler = Arc::new(handler);

        // Non-blocking listener pour pouvoir vérifier stop_flag
        listener.set_nonblocking(true).unwrap();

        let handle = thread::spawn(move || {
            while !stop_clone.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let h = handler.clone();
                        // Un thread par connexion pour paralléliser les réponses
                        thread::spawn(move || {
                            let mut stream = stream;
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(3000)));
                            let _ = stream.set_write_timeout(Some(Duration::from_millis(3000)));
                            let mut buf = [0u8; 65536];
                            let mut total_req = Vec::new();
                            loop {
                                match stream.read(&mut buf) {
                                    Ok(0) => break,
                                    Ok(n) => {
                                        total_req.extend_from_slice(&buf[..n]);
                                        if total_req.windows(4).any(|w| w == b"\r\n\r\n") {
                                            break;
                                        }
                                    }
                                    Err(_) => break,
                                }
                            }
                            if total_req.is_empty() {
                                return;
                            }
                            let req_str = String::from_utf8_lossy(&total_req);
                            let first_line = req_str.lines().next().unwrap_or("");
                            let (status_code, body) = h(first_line);
                            let status_text = match status_code {
                                200 => "OK",
                                404 => "Not Found",
                                500 => "Internal Server Error",
                                _ => "Response",
                            };
                            let response = format!(
                                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                status_code, status_text, body.len(), body
                            );
                            let _ = stream.write_all(response.as_bytes());
                            let _ = stream.flush();
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        // Courte pause pour laisser le thread démarrer
        thread::sleep(Duration::from_millis(30));

        (format!("http://127.0.0.1:{}", port), stop, handle)
    }

    fn parse_query_param(url_line: &str, param: &str) -> Option<usize> {
        let key = format!("{}=", param);
        if let Some(pos) = url_line.find(&key) {
            let rest = &url_line[pos + key.len()..];
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            rest[..end].parse::<usize>().ok()
        } else {
            None
        }
    }

    #[test]
    fn test_pagination_more_than_500_rows() {
        let (_guard, db_path) = setup_test_db();
        let total_rows = 650usize;

        // Génération de 650 enregistrements pour la table classes
        let mut all_classes = Vec::with_capacity(total_rows);
        for i in 0..total_rows {
            all_classes.push(json!({
                "id": format!("class-test-500-{:04}", i),
                "school_id": "school-sync-1",
                "academic_year_id": "ay-1",
                "name": format!("Classe 500-{:04}", i),
                "level": "CE1",
                "updated_at": format!("2026-02-01T{:02}:{:02}:{:02}Z", (i / 3600) % 24, (i / 60) % 60, i % 60)
            }));
        }

        let classes_data = Arc::new(all_classes);
        let classes_clone = classes_data.clone();

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(move |line| {
            if line.contains("/rest/v1/classes") {
                // Vérifier la présence du tri déterministe et de la pagination
                assert!(
                    line.contains("order=updated_at.asc,id.asc"),
                    "Tri déterministe absent: {}",
                    line
                );
                assert!(
                    line.contains(&format!("limit={}", INBOUND_PAGE_SIZE)),
                    "Limit absent ou erroné: {}",
                    line
                );

                let offset = parse_query_param(line, "offset").unwrap_or(0);
                if offset >= classes_clone.len() {
                    (200, "[]".to_string())
                } else {
                    let end = std::cmp::min(offset + INBOUND_PAGE_SIZE, classes_clone.len());
                    let slice = &classes_clone[offset..end];
                    (200, serde_json::to_string(slice).unwrap())
                }
            } else {
                // Toutes les autres tables renvoient une liste vide
                (200, "[]".to_string())
            }
        });

        let client = Client::new();
        let result = Runtime::new().unwrap().block_on(async {
            process_inbox(
                &db_path,
                &client,
                &mock_url,
                "test_anon_key",
                "test_jwt_token",
            )
            .await
        });

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();

        assert!(result.is_ok(), "process_inbox a échoué: {:?}", result);

        // Vérification dans SQLite : exactement 650 lignes sans doublon
        let conn = Connection::open(&db_path).unwrap();
        let total_count: usize = conn
            .query_row("SELECT COUNT(*) FROM classes", [], |r| r.get::<_, i64>(0))
            .unwrap() as usize;
        let distinct_count: usize = conn
            .query_row("SELECT COUNT(DISTINCT id) FROM classes", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap() as usize;
        assert_eq!(
            total_count, 650,
            "Le nombre total de classes récupérées doit être 650"
        );
        assert_eq!(
            distinct_count, 650,
            "Aucun doublon d'id ne doit être présent"
        );

        // sync_inbox doit avoir appliqué tous les items
        let pending_count: usize = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_inbox WHERE status = 'PENDING'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap() as usize;
        assert_eq!(
            pending_count, 0,
            "Tous les items de sync_inbox doivent être appliqués"
        );

        let applied_count: usize = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_inbox WHERE status = 'APPLIED'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap() as usize;
        assert_eq!(
            applied_count, 650,
            "Exactement 650 items doivent être passés au statut APPLIED"
        );

        // Curseur sauvegardé et non vide
        let cursor = load_inbound_cursor(&db_path).unwrap();
        assert!(
            !cursor.is_empty(),
            "Le curseur entrant doit être mis à jour après succès"
        );
    }

    #[test]
    fn test_pagination_more_than_1000_rows() {
        let (_guard, db_path) = setup_test_db();
        let total_rows = 1250usize;

        // Génération de 1250 enregistrements (nécessite 3 pages : 500, 500, 250)
        let mut all_classes = Vec::with_capacity(total_rows);
        for i in 0..total_rows {
            all_classes.push(json!({
                "id": format!("class-test-1000-{:04}", i),
                "school_id": "school-sync-1000",
                "academic_year_id": "ay-1",
                "name": format!("Classe 1000-{:04}", i),
                "level": "CM2",
                "updated_at": format!("2026-03-01T{:02}:{:02}:{:02}Z", (i / 3600) % 24, (i / 60) % 60, i % 60)
            }));
        }

        let classes_data = Arc::new(all_classes);
        let classes_clone = classes_data.clone();

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(move |line| {
            if line.contains("/rest/v1/classes") {
                assert!(line.contains("order=updated_at.asc,id.asc"));
                assert!(line.contains(&format!("limit={}", INBOUND_PAGE_SIZE)));

                let offset = parse_query_param(line, "offset").unwrap_or(0);
                if offset >= classes_clone.len() {
                    (200, "[]".to_string())
                } else {
                    let end = std::cmp::min(offset + INBOUND_PAGE_SIZE, classes_clone.len());
                    let slice = &classes_clone[offset..end];
                    (200, serde_json::to_string(slice).unwrap())
                }
            } else {
                (200, "[]".to_string())
            }
        });

        let client = Client::new();
        let result = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon_key", "jwt_token").await
        });

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();

        assert!(
            result.is_ok(),
            "process_inbox pour 1250 lignes a échoué: {:?}",
            result
        );

        let conn = Connection::open(&db_path).unwrap();
        let total_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM classes", [], |r| r.get::<_, i64>(0))
            .unwrap();
        let distinct_count: i64 = conn
            .query_row("SELECT COUNT(DISTINCT id) FROM classes", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap();
        assert_eq!(
            total_count, 1250,
            "Le total doit être exactement de 1250 classes"
        );
        assert_eq!(
            distinct_count, 1250,
            "Aucun doublon ne doit exister sur 1250 enregistrements"
        );

        let pending_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_inbox WHERE status = 'PENDING'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap();
        assert_eq!(
            pending_count, 0,
            "Toutes les 1250 lignes doivent être appliquées"
        );
    }

    #[test]
    fn test_pagination_idempotence_no_duplicates_on_resync() {
        let (_guard, db_path) = setup_test_db();
        let total_rows = 600usize;

        let mut all_classes = Vec::with_capacity(total_rows);
        for i in 0..total_rows {
            all_classes.push(json!({
                "id": format!("class-idem-{:04}", i),
                "school_id": "school-idem",
                "academic_year_id": "ay-idem",
                "name": format!("Classe Idem-{:04}", i),
                "level": "6eme",
                "updated_at": format!("2026-04-01T{:02}:{:02}:{:02}Z", (i / 3600) % 24, (i / 60) % 60, i % 60)
            }));
        }

        let classes_data = Arc::new(all_classes);
        let classes_clone = classes_data.clone();

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(move |line| {
            if line.contains("/rest/v1/classes") {
                let offset = parse_query_param(line, "offset").unwrap_or(0);
                if offset >= classes_clone.len() {
                    (200, "[]".to_string())
                } else {
                    let end = std::cmp::min(offset + INBOUND_PAGE_SIZE, classes_clone.len());
                    let slice = &classes_clone[offset..end];
                    (200, serde_json::to_string(slice).unwrap())
                }
            } else {
                (200, "[]".to_string())
            }
        });

        let client = Client::new();

        // 1ère synchronisation
        let res1 = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon_key", "jwt_token").await
        });
        assert!(res1.is_ok());

        // 2ème synchronisation avec les mêmes données (pour tester l'idempotence et l'absence de doublons)
        let res2 = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon_key", "jwt_token").await
        });
        assert!(res2.is_ok());

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();

        let conn = Connection::open(&db_path).unwrap();
        let total_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM classes", [], |r| r.get::<_, i64>(0))
            .unwrap();
        let distinct_count: i64 = conn
            .query_row("SELECT COUNT(DISTINCT id) FROM classes", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap();
        assert_eq!(
            total_count, 600,
            "Après re-sync, le compte de classes doit rester exactement 600"
        );
        assert_eq!(
            distinct_count, 600,
            "Aucun doublon ne doit avoir été créé lors de la ré-exécution"
        );
    }

    #[test]
    fn test_pagination_failure_does_not_advance_cursor() {
        let (_guard, db_path) = setup_test_db();
        let initial_cursor = "2026-01-01T00:00:00Z";
        save_inbound_cursor(&db_path, initial_cursor);

        // Simulation d'une panne serveur HTTP 500 sur la 2ème page (offset 500)
        let (mock_url, stop_flag, server_handle) = spawn_mock_server(|line| {
            if line.contains("/rest/v1/academic_years") {
                let offset = parse_query_param(line, "offset").unwrap_or(0);
                if offset == 0 {
                    // Page 1 retourne 500 éléments
                    let mut page = Vec::with_capacity(500);
                    for i in 0..500 {
                        page.push(json!({
                            "id": format!("ay-fail-{:04}", i),
                            "school_id": "school-fail",
                            "name": format!("AY {}", i),
                            "updated_at": "2026-05-01T00:00:00Z"
                        }));
                    }
                    (200, serde_json::to_string(&page).unwrap())
                } else {
                    // Page 2 : panne HTTP 500
                    (500, "{\"error\": \"Internal server error\"}".to_string())
                }
            } else {
                (200, "[]".to_string())
            }
        });

        let client = Client::new();
        let result = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon_key", "jwt_token").await
        });

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();

        assert!(
            result.is_err(),
            "Le cycle doit échouer si une page renvoie une erreur serveur 500"
        );

        // Vérification cruciale : le curseur de synchronisation entrant N'A PAS été avancé
        let cursor_after = load_inbound_cursor(&db_path).unwrap();
        assert_eq!(
            cursor_after, initial_cursor,
            "En cas d'échec sur une page intermédiaire, le curseur entrant ne doit pas être avancé afin d'éviter toute perte de données"
        );
    }
    #[test]
    fn test_upsert_subjects_local() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        let payload = json!({"id":"subject-test-1","school_id":"school-sync-1","name":"Mathématiques","code":"MATH","color":"#123456","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "subjects", &payload).unwrap();
        let code: String = conn
            .query_row(
                "SELECT code FROM subjects WHERE id = 'subject-test-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(code, "MATH");
        let other = json!({"id":"subject-test-2","school_id":"school-sync-1000","name":"Français","code":"FR","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "subjects", &other).unwrap();
        let count_a: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM subjects WHERE school_id = 'school-sync-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let count_b: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM subjects WHERE school_id = 'school-sync-1000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_a, 1);
        assert_eq!(count_b, 1);
    }

    #[test]
    fn test_upsert_grade_types_local() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        let payload = json!({"id":"gt-test-1","school_id":"school-sync-1","name":"Examen","max_score":20.0,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "grade_types", &payload).unwrap();
        let max_score: f64 = conn
            .query_row(
                "SELECT max_score FROM grade_types WHERE id = 'gt-test-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(max_score, 20.0);
        let other = json!({"id":"gt-test-2","school_id":"school-sync-1000","name":"Contrôle","max_score":20.0,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "grade_types", &other).unwrap();
        let count_a: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM grade_types WHERE school_id = 'school-sync-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let count_b: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM grade_types WHERE school_id = 'school-sync-1000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_a, 1);
        assert_eq!(count_b, 1);
    }

    #[test]
    fn test_upsert_grading_periods_local() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        let payload = json!({"id":"gp-test-1","school_id":"school-sync-1","academic_year_id":"ay-1","class_id":"cls-1","name":"Trimestre 1","period_order":1,"is_active":true,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "grading_periods", &payload).unwrap();
        let (period_order, is_active, class_id): (i64, i64, Option<String>) = conn
            .query_row(
                "SELECT period_order, is_active, class_id FROM grading_periods WHERE id = 'gp-test-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(period_order, 1);
        assert_eq!(is_active, 1);
        assert_eq!(class_id.as_deref(), Some("cls-1"));
        // Mise à jour de class_id via ON CONFLICT DO UPDATE
        let updated = json!({"id":"gp-test-1","school_id":"school-sync-1","academic_year_id":"ay-1","class_id":"cls-2","name":"Trimestre 1","period_order":1,"is_active":true,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-02T00:00:00Z"});
        upsert_entity(&conn, "grading_periods", &updated).unwrap();
        let updated_class_id: Option<String> = conn
            .query_row(
                "SELECT class_id FROM grading_periods WHERE id = 'gp-test-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updated_class_id.as_deref(), Some("cls-2"));
        let other = json!({"id":"gp-test-2","school_id":"school-sync-1000","academic_year_id":"ay-1000","name":"Trimestre 1","period_order":1,"is_active":false,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "grading_periods", &other).unwrap();
        let (count_a, other_class_id): (i64, Option<String>) = (
            conn.query_row(
                "SELECT COUNT(*) FROM grading_periods WHERE school_id = 'school-sync-1'",
                [],
                |r| r.get(0),
            )
            .unwrap(),
            conn.query_row(
                "SELECT class_id FROM grading_periods WHERE id = 'gp-test-2'",
                [],
                |r| r.get(0),
            )
            .unwrap(),
        );
        let count_b: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM grading_periods WHERE school_id = 'school-sync-1000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_a, 1);
        assert_eq!(count_b, 1);
        assert_eq!(other_class_id, None);
    }

    #[test]
    fn test_upsert_timetable_slots_local() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO classes (id, school_id, academic_year_id, name) VALUES ('cls-1', 'school-sync-1', 'ay-1', '6A')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO subjects (id, school_id, name, code, created_at, updated_at) VALUES ('sub-1', 'school-sync-1', 'Maths', 'MAT', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'), ('sub-2', 'school-sync-1', 'Français', 'FR', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        let payload = json!({
            "id": "tt-1",
            "school_id": "school-sync-1",
            "academic_year_id": "ay-1",
            "class_id": "cls-1",
            "day_of_week": 1,
            "slot_index": 0,
            "subject_id": "sub-1",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        upsert_entity(&conn, "timetable_slots", &payload).unwrap();

        let (day, slot, subject): (i64, i64, Option<String>) = conn
            .query_row(
                "SELECT day_of_week, slot_index, subject_id FROM timetable_slots WHERE id = 'tt-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(day, 1);
        assert_eq!(slot, 0);
        assert_eq!(subject.as_deref(), Some("sub-1"));

        // Conflit sur (academic_year_id, class_id, day_of_week, slot_index) avec nouvel ID distant
        let remote_override = json!({
            "id": "tt-remote-2",
            "school_id": "school-sync-1",
            "academic_year_id": "ay-1",
            "class_id": "cls-1",
            "day_of_week": 1,
            "slot_index": 0,
            "subject_id": "sub-2",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-02T00:00:00Z"
        });
        upsert_entity(&conn, "timetable_slots", &remote_override).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM timetable_slots WHERE class_id = 'cls-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let (persisted_id, updated_subject): (String, Option<String>) = conn
            .query_row(
                "SELECT id, subject_id FROM timetable_slots WHERE class_id = 'cls-1' AND day_of_week = 1 AND slot_index = 0",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(persisted_id, "tt-remote-2");
        assert_eq!(updated_subject.as_deref(), Some("sub-2"));
    }

    #[test]
    fn test_upsert_class_subjects_local() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        let subject = json!({"id":"subject-cs-1","school_id":"school-sync-1","name":"Mathématiques","code":"MATH","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "subjects", &subject).unwrap();
        conn.execute("INSERT OR IGNORE INTO classes (id, school_id, academic_year_id, name) VALUES ('class-cs-1', 'school-sync-1', 'ay-1', '6A')", []).unwrap();
        let payload = json!({"id":"cs-test-1","school_id":"school-sync-1","academic_year_id":"ay-1","class_id":"class-cs-1","subject_id":"subject-cs-1","coefficient":2.5,"teacher_id":"teacher-1","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "class_subjects", &payload).unwrap();
        let coefficient: f64 = conn
            .query_row(
                "SELECT coefficient FROM class_subjects WHERE id = 'cs-test-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let subject_id: String = conn
            .query_row(
                "SELECT subject_id FROM class_subjects WHERE id = 'cs-test-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(coefficient, 2.5);
        assert_eq!(subject_id, "subject-cs-1");
        let other_subject = json!({"id":"subject-cs-2","school_id":"school-sync-1000","name":"Français","code":"FR","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "subjects", &other_subject).unwrap();
        conn.execute("INSERT OR IGNORE INTO classes (id, school_id, academic_year_id, name) VALUES ('class-cs-2', 'school-sync-1000', 'ay-1000', '6B')", []).unwrap();
        let other = json!({"id":"cs-test-2","school_id":"school-sync-1000","academic_year_id":"ay-1000","class_id":"class-cs-2","subject_id":"subject-cs-2","coefficient":1.0,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "class_subjects", &other).unwrap();
        let count_a: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM class_subjects WHERE school_id = 'school-sync-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let count_b: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM class_subjects WHERE school_id = 'school-sync-1000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_a, 1);
        assert_eq!(count_b, 1);
    }

    #[test]
    fn test_upsert_teacher_assignments_local() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        let subject = json!({"id":"subject-ta-1","school_id":"school-sync-1","name":"Mathématiques","code":"MATH","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "subjects", &subject).unwrap();
        conn.execute("INSERT OR IGNORE INTO classes (id, school_id, academic_year_id, name) VALUES ('class-ta-1', 'school-sync-1', 'ay-1', '6A')", []).unwrap();
        let class_subject = json!({"id":"cs-ta-1","school_id":"school-sync-1","academic_year_id":"ay-1","class_id":"class-ta-1","subject_id":"subject-ta-1","coefficient":1.0,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "class_subjects", &class_subject).unwrap();
        let payload = json!({"id":"ta-test-1","school_id":"school-sync-1","academic_year_id":"ay-1","teacher_id":"teacher-1","class_subject_id":"cs-ta-1","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "teacher_assignments", &payload).unwrap();
        let teacher_id: String = conn
            .query_row(
                "SELECT teacher_id FROM teacher_assignments WHERE id = 'ta-test-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let class_subject_id: String = conn
            .query_row(
                "SELECT class_subject_id FROM teacher_assignments WHERE id = 'ta-test-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(teacher_id, "teacher-1");
        assert_eq!(class_subject_id, "cs-ta-1");
        let other = json!({"id":"ta-test-2","school_id":"school-sync-1000","academic_year_id":"ay-1","teacher_id":"teacher-2","class_subject_id":"cs-ta-1","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "teacher_assignments", &other).unwrap();
        let count_a: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM teacher_assignments WHERE school_id = 'school-sync-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let count_b: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM teacher_assignments WHERE school_id = 'school-sync-1000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_a, 1);
        assert_eq!(count_b, 1);
    }

    #[test]
    fn test_upsert_grades_local() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute("INSERT OR IGNORE INTO students (id, school_id, first_name, last_name) VALUES ('student-grade-1', 'school-sync-1', 'Jean', 'Dupont')", []).unwrap();
        conn.execute("INSERT OR IGNORE INTO enrollments (id, school_id, academic_year_id, student_id, status, enrollment_type) VALUES ('enrollment-grade-1', 'school-sync-1', 'ay-1', 'student-grade-1', 'ACTIVE', 'NEW')", []).unwrap();
        let subject = json!({"id":"subject-grade-1","school_id":"school-sync-1","name":"Mathématiques","code":"MATH","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "subjects", &subject).unwrap();
        conn.execute("INSERT OR IGNORE INTO classes (id, school_id, academic_year_id, name) VALUES ('class-grade-1', 'school-sync-1', 'ay-1', '6A')", []).unwrap();
        let class_subject = json!({"id":"cs-grade-1","school_id":"school-sync-1","academic_year_id":"ay-1","class_id":"class-grade-1","subject_id":"subject-grade-1","coefficient":1.0,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "class_subjects", &class_subject).unwrap();
        let grade_type = json!({"id":"gt-grade-1","school_id":"school-sync-1","name":"Examen","max_score":20.0,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "grade_types", &grade_type).unwrap();
        let grading_period = json!({"id":"gp-grade-1","school_id":"school-sync-1","academic_year_id":"ay-1","name":"Trimestre 1","period_order":1,"is_active":true,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "grading_periods", &grading_period).unwrap();
        let payload = json!({"id":"grade-test-1","school_id":"school-sync-1","academic_year_id":"ay-1","enrollment_id":"enrollment-grade-1","student_id":"student-grade-1","class_subject_id":"cs-grade-1","grading_period_id":"gp-grade-1","grade_type_id":"gt-grade-1","score":14.5,"max_score":20.0,"evaluation_date":"2026-02-01","notes":"Bien","recorded_by":"user-1","is_absent":false,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "grades", &payload).unwrap();
        let score: f64 = conn
            .query_row(
                "SELECT score FROM grades WHERE id = 'grade-test-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let is_absent: i64 = conn
            .query_row(
                "SELECT is_absent FROM grades WHERE id = 'grade-test-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(score, 14.5);
        assert_eq!(is_absent, 0);
        let absent = json!({"id":"grade-test-absent","school_id":"school-sync-1","academic_year_id":"ay-1","enrollment_id":"enrollment-grade-1","student_id":"student-grade-1","class_subject_id":"cs-grade-1","grading_period_id":"gp-grade-1","grade_type_id":"gt-grade-1","score":14.5,"max_score":20.0,"is_absent":1,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "grades", &absent).unwrap();
        let (absent_score, absent_flag): (f64, i64) = conn
            .query_row(
                "SELECT score, is_absent FROM grades WHERE id = 'grade-test-absent'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(absent_score, 0.0);
        assert_eq!(absent_flag, 1);
        let other = json!({"id":"grade-test-2","school_id":"school-sync-1000","academic_year_id":"ay-1","enrollment_id":"enrollment-grade-1","student_id":"student-grade-1","class_subject_id":"cs-grade-1","grading_period_id":"gp-grade-1","grade_type_id":"gt-grade-1","score":10.0,"max_score":20.0,"is_absent":false,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "grades", &other).unwrap();
        let count_a: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM grades WHERE school_id = 'school-sync-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let count_b: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM grades WHERE school_id = 'school-sync-1000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_a, 2);
        assert_eq!(count_b, 1);
    }

    #[test]
    fn test_upsert_staff_local() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        let payload = json!({
            "id": "staff-test-1",
            "school_id": "school-sync-1",
            "nom": "Dupont",
            "prenoms": "Jean",
            "telephone_principal": "111",
            "est_actif": true,
            "est_prof_principal": true,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        upsert_entity(&conn, "staff", &payload).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM staff WHERE school_id = 'school-sync-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        let (phone, actif, prof_princ): (String, i64, i64) = conn.query_row(
            "SELECT telephone_principal, est_actif, est_prof_principal FROM staff WHERE id = 'staff-test-1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        ).unwrap();
        assert_eq!(phone, "111");
        assert_eq!(actif, 1);
        assert_eq!(prof_princ, 1);

        let updated = json!({
            "id": "staff-test-1",
            "school_id": "school-sync-1",
            "nom": "Dupont",
            "prenoms": "Jean",
            "telephone_principal": "999",
            "est_actif": false,
            "est_prof_principal": false,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-02T00:00:00Z"
        });
        upsert_entity(&conn, "staff", &updated).unwrap();
        let (phone_updated, actif_updated): (String, i64) = conn
            .query_row(
                "SELECT telephone_principal, est_actif FROM staff WHERE id = 'staff-test-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(phone_updated, "999");
        assert_eq!(actif_updated, 0);

        let other = json!({"id":"staff-test-2","school_id":"school-sync-1000","nom":"Autre","prenoms":"Ecole","created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"});
        upsert_entity(&conn, "staff", &other).unwrap();
        let count_a: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM staff WHERE school_id = 'school-sync-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let count_b: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM staff WHERE school_id = 'school-sync-1000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_a, 1);
        assert_eq!(count_b, 1);
    }

    #[test]
    fn test_inbound_resume_after_local_failure() {
        let (_guard, db_path) = setup_test_db();
        let failing_row = json!({
            "id": "cs-resume-1",
            "school_id": "school-sync-1",
            "academic_year_id": "ay-1",
            "class_id": "class-missing",
            "subject_id": "subject-missing",
            "coefficient": 1.0,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let rows = Arc::new(vec![failing_row.clone()]);
        let rows_clone = rows.clone();

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(move |line| {
            if line.contains("/rest/v1/class_subjects") {
                (200, serde_json::to_string(&*rows_clone).unwrap())
            } else {
                (200, "[]".to_string())
            }
        });

        let client = Client::new();
        let first = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });
        assert!(first.is_err(), "le premier cycle doit échouer");
        assert!(
            load_inbound_cursor(&db_path).unwrap_or_default().is_empty(),
            "le curseur ne doit pas progresser après un échec"
        );

        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO subjects (id, school_id, name, code, created_at, updated_at) VALUES ('subject-missing', 'school-sync-1', 'Matière', 'MAT', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO classes (id, school_id, academic_year_id, name) VALUES ('class-missing', 'school-sync-1', 'ay-1', '6A')",
            [],
        )
        .unwrap();

        let second = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });
        assert!(
            second.is_ok(),
            "le second cycle doit réussir : {:?}",
            second
        );

        let count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM class_subjects WHERE id = 'cs-resume-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "la ligne doit être appliquée après reprise");

        assert!(
            !load_inbound_cursor(&db_path).unwrap_or_default().is_empty(),
            "le curseur doit progresser après le succès"
        );

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();
    }

    #[test]
    fn test_inbound_cursor_two_tables_one_failure() {
        let (_guard, db_path) = setup_test_db();
        let valid_subject = json!({
            "id": "subject-ok-1",
            "school_id": "school-sync-1",
            "name": "Mathématiques",
            "code": "MATH",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let failing_class_subject = json!({
            "id": "cs-fail-2",
            "school_id": "school-sync-1",
            "academic_year_id": "ay-1",
            "class_id": "class-missing-2",
            "subject_id": "subject-missing-2",
            "coefficient": 1.0,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let subjects = Arc::new(vec![valid_subject.clone()]);
        let class_subjects = Arc::new(vec![failing_class_subject.clone()]);
        let subjects_clone = subjects.clone();
        let class_subjects_clone = class_subjects.clone();

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(move |line| {
            if line.contains("/rest/v1/subjects") {
                (200, serde_json::to_string(&*subjects_clone).unwrap())
            } else if line.contains("/rest/v1/class_subjects") {
                (200, serde_json::to_string(&*class_subjects_clone).unwrap())
            } else {
                (200, "[]".to_string())
            }
        });

        let client = Client::new();
        let first = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });
        assert!(first.is_err(), "le cycle doit échouer si une table échoue");

        let subject_count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM subjects WHERE id = 'subject-ok-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(subject_count, 1, "la table réussie peut être appliquée");

        assert!(
            load_inbound_cursor(&db_path).unwrap_or_default().is_empty(),
            "le curseur ne doit pas progresser si une table échoue"
        );

        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO subjects (id, school_id, name, code, created_at, updated_at) VALUES ('subject-missing-2', 'school-sync-1', 'Matière', 'MAT2', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO classes (id, school_id, academic_year_id, name) VALUES ('class-missing-2', 'school-sync-1', 'ay-1', '6B')",
            [],
        )
        .unwrap();

        let second = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });
        assert!(
            second.is_ok(),
            "le cycle suivant doit réussir : {:?}",
            second
        );

        let cs_count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM class_subjects WHERE id = 'cs-fail-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cs_count, 1, "la table en échec doit être reprise");

        assert!(
            !load_inbound_cursor(&db_path).unwrap_or_default().is_empty(),
            "le curseur doit progresser après succès complet"
        );

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();
    }

    #[test]
    fn test_outbound_temporary_then_success() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-temp', 'school-sync-1', 'subjects', 'subject-temp-1', 'INSERT', '{\"id\":\"subject-temp-1\",\"school_id\":\"school-sync-1\",\"name\":\"Math\",\"code\":\"MATH\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\"}', 'PENDING')",
            [],
        ).unwrap();

        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter_clone = counter.clone();
        let (mock_url, stop_flag, server_handle) = spawn_mock_server(move |line| {
            if line.contains("/rest/v1/subjects") {
                let n = counter_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if n == 0 {
                    (503, "temporary".to_string())
                } else {
                    (201, "".to_string())
                }
            } else {
                (200, "[]".to_string())
            }
        });

        let client = Client::new();
        let first = Runtime::new().unwrap().block_on(async {
            process_outbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });
        // Un échec temporaire ne fait pas échouer tout le cycle, mais la mutation
        // ne doit pas être marquée SYNCED.
        let _ = first;

        let status: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT status FROM pending_mutations WHERE id = 'm-temp'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            status, "PENDING",
            "la mutation temporaire doit rester PENDING"
        );

        let second = Runtime::new().unwrap().block_on(async {
            process_outbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });
        assert!(
            second.is_ok(),
            "la seconde tentative doit réussir : {:?}",
            second
        );

        let status: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT status FROM pending_mutations WHERE id = 'm-temp'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            status, "SYNCED",
            "la mutation doit être SYNCED après succès"
        );

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();
    }

    #[test]
    fn test_outbound_attempt_limit_retry() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status, attempt_count) VALUES ('m-limit', 'school-sync-1', 'subjects', 'subject-limit', 'INSERT', '{\"id\":\"subject-limit\",\"school_id\":\"school-sync-1\",\"name\":\"Math\",\"code\":\"MATH\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\"}', 'FAILED', 5)",
            [],
        ).unwrap();

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(|_| (201, "".to_string()));
        let client = Client::new();
        let result = Runtime::new().unwrap().block_on(async {
            process_outbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });
        assert!(result.is_ok());

        let status: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT status FROM pending_mutations WHERE id = 'm-limit'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            status, "FAILED",
            "une mutation épuisée ne doit pas être envoyée automatiquement"
        );

        let requeued = retry_failed_mutations_internal(&db_path).unwrap();
        assert!(requeued >= 1);

        let result = Runtime::new().unwrap().block_on(async {
            process_outbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });
        assert!(result.is_ok());
        let status: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT status FROM pending_mutations WHERE id = 'm-limit'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            status, "SYNCED",
            "après reprise explicite, la mutation doit réussir"
        );

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();
    }

    #[test]
    fn test_outbound_multiple_batches() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        for i in 0..45 {
            conn.execute(
                &format!("INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-batch-{}', 'school-sync-1', 'subjects', 'subject-batch-{}', 'INSERT', '{{\"id\":\"subject-batch-{}\",\"school_id\":\"school-sync-1\",\"name\":\"Math\",\"code\":\"MATH\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\"}}', 'PENDING')", i, i, i),
                [],
            ).unwrap();
        }

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(|_| (201, "".to_string()));
        let client = Client::new();
        for _ in 0..5 {
            let _ = Runtime::new().unwrap().block_on(async {
                process_outbox(&db_path, &client, &mock_url, "anon-key", "token").await
            });
        }

        let count: i64 = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations WHERE status = 'SYNCED'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 45,
            "toutes les mutations des lots successifs doivent être synchronisées"
        );

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();
    }

    #[test]
    fn test_outbound_restart_persistence() {
        let (_guard, db_path) = setup_test_db();
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute(
                "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-restart', 'school-sync-1', 'subjects', 'subject-restart', 'INSERT', '{\"id\":\"subject-restart\",\"school_id\":\"school-sync-1\",\"name\":\"Math\",\"code\":\"MATH\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\"}', 'PENDING')",
                [],
            ).unwrap();
        }
        let conn = Connection::open(&db_path).unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM pending_mutations WHERE id = 'm-restart' AND status = 'PENDING'", [], |r| r.get(0)).unwrap();
        assert_eq!(
            count, 1,
            "la mutation doit survivre à la fermeture/réouverture de la connexion"
        );
    }

    #[test]
    fn test_outbound_definitive_errors_and_independent_progression() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-auth', 'school-sync-1', 'students', 'student-auth', 'INSERT', '{\"id\":\"student-auth\",\"school_id\":\"school-sync-1\",\"first_name\":\"Jean\",\"last_name\":\"Dupont\"}', 'PENDING')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-valid', 'school-sync-1', 'subjects', 'subject-valid', 'INSERT', '{\"id\":\"subject-valid\",\"school_id\":\"school-sync-1\",\"name\":\"Math\",\"code\":\"MATH\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\"}', 'PENDING')",
            [],
        ).unwrap();

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(|line| {
            if line.contains("/rest/v1/students") {
                (400, "bad request".to_string())
            } else if line.contains("/rest/v1/subjects") {
                (201, "".to_string())
            } else {
                (200, "[]".to_string())
            }
        });

        let client = Client::new();
        let _ = Runtime::new().unwrap().block_on(async {
            process_outbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });

        let status_auth: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT status FROM pending_mutations WHERE id = 'm-auth'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let error_auth: Option<String> = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT last_error FROM pending_mutations WHERE id = 'm-auth'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status_auth, "FAILED");
        assert!(error_auth.unwrap_or_default().contains("400"));

        let status_valid: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT status FROM pending_mutations WHERE id = 'm-valid'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            status_valid, "SYNCED",
            "une mutation indépendante doit progresser"
        );

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();
    }

    #[test]
    fn test_outbound_idempotence_operations() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        // INSERT déjà présent côté serveur : 409 puis PATCH.
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-ins', 'school-sync-1', 'subjects', 'subject-idem', 'INSERT', '{\"id\":\"subject-idem\",\"school_id\":\"school-sync-1\",\"name\":\"Math\",\"code\":\"MATH\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\"}', 'PENDING')",
            [],
        ).unwrap();
        // UPDATE
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-upd', 'school-sync-1', 'subjects', 'subject-upd', 'UPDATE', '{\"id\":\"subject-upd\",\"school_id\":\"school-sync-1\",\"name\":\"Math2\",\"code\":\"MATH2\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\"}', 'PENDING')",
            [],
        ).unwrap();
        // DELETE d'une ligne déjà absente côté serveur.
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-del', 'school-sync-1', 'subjects', 'subject-del', 'DELETE', '{\"id\":\"subject-del\"}', 'PENDING')",
            [],
        ).unwrap();

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(|line| {
            if line.contains("/rest/v1/subjects") && line.contains("POST") {
                (409, "duplicate".to_string())
            } else if line.contains("/rest/v1/subjects") && line.contains("PATCH") {
                (200, "".to_string())
            } else if line.contains("/rest/v1/subjects") && line.contains("DELETE") {
                (404, "not found".to_string())
            } else {
                (200, "[]".to_string())
            }
        });

        let client = Client::new();
        let _ = Runtime::new().unwrap().block_on(async {
            process_outbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();
    }

    #[test]
    fn test_outbound_school_id_isolation() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-school-a', 'school-sync-1', 'subjects', 'subject-a', 'INSERT', '{\"id\":\"subject-a\",\"school_id\":\"school-sync-1\",\"name\":\"Math\",\"code\":\"MATH\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\"}', 'PENDING')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES ('m-school-b', 'school-sync-1000', 'subjects', 'subject-b', 'INSERT', '{\"id\":\"subject-b\",\"school_id\":\"school-sync-1000\",\"name\":\"Français\",\"code\":\"FR\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\"}', 'PENDING')",
            [],
        ).unwrap();

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(|_| (201, "".to_string()));
        let client = Client::new();
        let _ = Runtime::new().unwrap().block_on(async {
            process_outbox(&db_path, &client, &mock_url, "anon-key", "token").await
        });

        let school_a: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT school_id FROM pending_mutations WHERE id = 'm-school-a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let school_b: String = Connection::open(&db_path)
            .unwrap()
            .query_row(
                "SELECT school_id FROM pending_mutations WHERE id = 'm-school-b'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(school_a, "school-sync-1");
        assert_eq!(school_b, "school-sync-1000");

        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();
    }

    #[test]
    fn test_dependency_order_pedagogical_structure() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        // 1. Vérification des rangs canoniques dans DEPENDENCY_ORDER
        let rank_sections = DEPENDENCY_ORDER
            .iter()
            .find(|(t, _)| *t == "sections")
            .unwrap()
            .1;
        let rank_levels = DEPENDENCY_ORDER
            .iter()
            .find(|(t, _)| *t == "levels")
            .unwrap()
            .1;
        let rank_series = DEPENDENCY_ORDER
            .iter()
            .find(|(t, _)| *t == "series")
            .unwrap()
            .1;
        let rank_classes = DEPENDENCY_ORDER
            .iter()
            .find(|(t, _)| *t == "classes")
            .unwrap()
            .1;

        assert!(
            rank_sections < rank_levels,
            "sections ({}) doit précéder levels ({})",
            rank_sections,
            rank_levels
        );
        assert!(
            rank_levels < rank_series,
            "levels ({}) doit précéder series ({})",
            rank_levels,
            rank_series
        );
        assert!(
            rank_series < rank_classes,
            "series ({}) doit précéder classes ({})",
            rank_series,
            rank_classes
        );

        // 2. Vérification du blocage effectif par blocking_parents
        // A. Section en attente bloque le niveau pour la même école
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
             VALUES ('m-sec-block', 'school-sync-1', 'sections', 'sec-1', 'INSERT', '{}', 'PENDING')",
            [],
        ).unwrap();
        let blockers_level = blocking_parents(&db_path, "levels", Some("school-sync-1"));
        assert!(
            blockers_level.contains(&"sections".to_string()),
            "levels doit être bloqué par sections en attente"
        );

        // Mais ne bloque PAS une autre école
        let blockers_other = blocking_parents(&db_path, "levels", Some("school-other"));
        assert!(
            blockers_other.is_empty(),
            "levels d'une autre école ne doit pas être bloqué"
        );

        // B. Niveau en attente bloque la série
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
             VALUES ('m-lev-block', 'school-sync-1', 'levels', 'lev-1', 'INSERT', '{}', 'PENDING')",
            [],
        ).unwrap();
        let blockers_series = blocking_parents(&db_path, "series", Some("school-sync-1"));
        assert!(
            blockers_series.contains(&"levels".to_string()),
            "series doit être bloqué par levels en attente"
        );

        // C. Série en attente bloque la classe
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
             VALUES ('m-ser-block', 'school-sync-1', 'series', 'ser-1', 'INSERT', '{}', 'PENDING')",
            [],
        ).unwrap();
        let blockers_class = blocking_parents(&db_path, "classes", Some("school-sync-1"));
        assert!(
            blockers_class.contains(&"series".to_string()),
            "classes doit être bloqué par series en attente"
        );
    }

    #[test]
    fn test_inbound_pedagogical_structure_upsert_and_update() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        // 1. Insertion entrante section
        let sec_payload = json!({
            "id": "sec-in-1",
            "school_id": "school-sync-1",
            "name": "Secondaire Général",
            "created_at": "2026-01-01T08:00:00Z",
            "updated_at": "2026-01-01T08:00:00Z"
        });
        upsert_entity(&conn, "sections", &sec_payload).expect("upsert section doit réussir");

        let sec_name: String = conn
            .query_row("SELECT name FROM sections WHERE id = 'sec-in-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(sec_name, "Secondaire Général");

        // 2. Insertion entrante level
        let lev_payload = json!({
            "id": "lev-in-1",
            "school_id": "school-sync-1",
            "section_id": "sec-in-1",
            "name": "Seconde",
            "level_order": 10,
            "created_at": "2026-01-01T08:05:00Z",
            "updated_at": "2026-01-01T08:05:00Z"
        });
        upsert_entity(&conn, "levels", &lev_payload).expect("upsert level doit réussir");

        let (lev_name, lev_order): (String, i64) = conn
            .query_row(
                "SELECT name, level_order FROM levels WHERE id = 'lev-in-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(lev_name, "Seconde");
        assert_eq!(lev_order, 10);

        // 3. Insertion entrante series
        let ser_payload = json!({
            "id": "ser-in-1",
            "school_id": "school-sync-1",
            "level_id": "lev-in-1",
            "name": "Scientifique S",
            "created_at": "2026-01-01T08:10:00Z",
            "updated_at": "2026-01-01T08:10:00Z"
        });
        upsert_entity(&conn, "series", &ser_payload).expect("upsert series doit réussir");

        let ser_name: String = conn
            .query_row("SELECT name FROM series WHERE id = 'ser-in-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(ser_name, "Scientifique S");

        // 4. Mise à jour entrante (id identique, contenu modifié)
        let lev_update = json!({
            "id": "lev-in-1",
            "school_id": "school-sync-1",
            "section_id": "sec-in-1",
            "name": "2nde Générale",
            "level_order": 11,
            "created_at": "2026-01-01T08:05:00Z",
            "updated_at": "2026-01-02T10:00:00Z"
        });
        upsert_entity(&conn, "levels", &lev_update).expect("update level doit réussir");

        let (lev_name_upd, lev_order_upd): (String, i64) = conn
            .query_row(
                "SELECT name, level_order FROM levels WHERE id = 'lev-in-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(lev_name_upd, "2nde Générale");
        assert_eq!(lev_order_upd, 11);

        let count_levels: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM levels WHERE id = 'lev-in-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count_levels, 1,
            "la mise à jour ne doit pas créer de doublon"
        );
    }

    #[test]
    fn test_soft_delete_pedagogical_structure() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        // Créer structure complète : section -> level -> series -> class
        conn.execute("INSERT INTO sections (id, school_id, name) VALUES ('sec-del-1', 'school-sync-1', 'Collège')", []).unwrap();
        conn.execute("INSERT INTO levels (id, school_id, section_id, name, level_order) VALUES ('lev-del-1', 'school-sync-1', 'sec-del-1', '6ème', 1)", []).unwrap();
        conn.execute("INSERT INTO series (id, school_id, level_id, name) VALUES ('ser-del-1', 'school-sync-1', 'lev-del-1', 'Série A')", []).unwrap();
        conn.execute(
            "INSERT INTO classes (id, school_id, academic_year_id, name, level_id, series_id)
             VALUES ('cls-del-1', 'school-sync-1', 'ay-1', '6ème A', 'lev-del-1', 'ser-del-1')",
            [],
        )
        .unwrap();

        // 1. Suppression de la série : la classe perd son series_id mais conserve son level_id
        soft_delete_entity(&conn, "series", "ser-del-1", Some("school-sync-1"))
            .expect("suppression series doit réussir");
        let (cls_lev, cls_ser): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT level_id, series_id FROM classes WHERE id = 'cls-del-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cls_lev, Some("lev-del-1".to_string()));
        assert_eq!(
            cls_ser, None,
            "series_id de la classe doit être NULL après suppression de la série"
        );

        let ser_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM series WHERE id = 'ser-del-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ser_count, 0);

        // 2. Re-créer une série et ré-associer la classe
        conn.execute("INSERT INTO series (id, school_id, level_id, name) VALUES ('ser-del-2', 'school-sync-1', 'lev-del-1', 'Série B')", []).unwrap();
        conn.execute(
            "UPDATE classes SET series_id = 'ser-del-2' WHERE id = 'cls-del-1'",
            [],
        )
        .unwrap();

        // 3. Suppression du level : la classe perd son level_id ET son series_id, et la série liée est purgée
        soft_delete_entity(&conn, "levels", "lev-del-1", Some("school-sync-1"))
            .expect("suppression level doit réussir");
        let (cls_lev2, cls_ser2): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT level_id, series_id FROM classes WHERE id = 'cls-del-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cls_lev2, None, "level_id doit être NULL");
        assert_eq!(
            cls_ser2, None,
            "series_id doit être NULL car la série appartenait au niveau supprimé"
        );

        let ser2_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM series WHERE id = 'ser-del-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            ser2_count, 0,
            "la série dépendante du niveau doit être supprimée"
        );

        // 4. Test suppression d'une section entière avec enfants
        conn.execute("INSERT INTO sections (id, school_id, name) VALUES ('sec-del-2', 'school-sync-1', 'Lycée')", []).unwrap();
        conn.execute("INSERT INTO levels (id, school_id, section_id, name, level_order) VALUES ('lev-del-2', 'school-sync-1', 'sec-del-2', 'Terminale', 12)", []).unwrap();
        conn.execute("INSERT INTO series (id, school_id, level_id, name) VALUES ('ser-del-3', 'school-sync-1', 'lev-del-2', 'Terminale D')", []).unwrap();
        conn.execute(
            "INSERT INTO classes (id, school_id, academic_year_id, name, level_id, series_id)
             VALUES ('cls-del-2', 'school-sync-1', 'ay-1', 'TD 1', 'lev-del-2', 'ser-del-3')",
            [],
        )
        .unwrap();

        soft_delete_entity(&conn, "sections", "sec-del-2", Some("school-sync-1"))
            .expect("suppression section doit réussir");

        let sec2_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sections WHERE id = 'sec-del-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let lev2_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM levels WHERE id = 'lev-del-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let ser3_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM series WHERE id = 'ser-del-3'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sec2_count, 0);
        assert_eq!(lev2_count, 0);
        assert_eq!(ser3_count, 0);

        let (cls_lev3, cls_ser3): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT level_id, series_id FROM classes WHERE id = 'cls-del-2'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cls_lev3, None);
        assert_eq!(cls_ser3, None);
    }

    #[test]
    fn test_school_isolation_pedagogical_structure() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        // 1. Rejet si school_id n'existe pas localement
        let sec_unknown_school = json!({
            "id": "sec-ghost-1",
            "school_id": "school-ghost-9999",
            "name": "Section Fantôme",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let res = upsert_entity(&conn, "sections", &sec_unknown_school);
        assert!(
            res.is_err(),
            "L'insertion d'une section pour une école inconnue localement doit échouer"
        );
        assert!(res.unwrap_err().contains("Isolation école violée"));

        // 2. Création valide pour school-sync-1 et school-sync-1000
        let sec_school_a = json!({
            "id": "sec-a",
            "school_id": "school-sync-1",
            "name": "Primaire Ecole A",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let sec_school_b = json!({
            "id": "sec-b",
            "school_id": "school-sync-1000",
            "name": "Primaire Ecole B",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        upsert_entity(&conn, "sections", &sec_school_a).unwrap();
        upsert_entity(&conn, "sections", &sec_school_b).unwrap();

        // 3. Rejet d'un level pour school-sync-1 avec section_id de school-sync-1000
        let lev_cross_school = json!({
            "id": "lev-cross-1",
            "school_id": "school-sync-1",
            "section_id": "sec-b", // appartient à school-sync-1000 !
            "name": "CM2 Piraté",
            "level_order": 5,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let res_cross = upsert_entity(&conn, "levels", &lev_cross_school);
        assert!(
            res_cross.is_err(),
            "L'insertion d'un niveau référençant une section d'une autre école doit échouer"
        );
        assert!(res_cross.unwrap_err().contains("Violation d'intégrité"));

        // 4. Rejet d'une série pour school-sync-1 avec level_id de school-sync-1000
        let lev_school_b = json!({
            "id": "lev-b",
            "school_id": "school-sync-1000",
            "section_id": "sec-b",
            "name": "CM2 Ecole B",
            "level_order": 5,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        upsert_entity(&conn, "levels", &lev_school_b).unwrap();

        let ser_cross_school = json!({
            "id": "ser-cross-1",
            "school_id": "school-sync-1",
            "level_id": "lev-b", // appartient à school-sync-1000 !
            "name": "Série Piratée",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let res_ser_cross = upsert_entity(&conn, "series", &ser_cross_school);
        assert!(
            res_ser_cross.is_err(),
            "L'insertion d'une série référençant un niveau d'une autre école doit échouer"
        );
        assert!(res_ser_cross.unwrap_err().contains("Violation d'intégrité"));

        // 5. Étanchéité des données : les données de school-sync-1 et school-sync-1000 restent isolées
        let count_sec_a: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sections WHERE school_id = 'school-sync-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let count_sec_b: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sections WHERE school_id = 'school-sync-1000'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count_sec_a, 1);
        assert_eq!(count_sec_b, 1);
    }

    #[test]
    fn test_upsert_id_collision_rejected() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        // Insérer section légitime pour school-sync-1
        let sec_legit = json!({
            "id": "sec-shared-id-1",
            "school_id": "school-sync-1",
            "name": "Section Originale",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        upsert_entity(&conn, "sections", &sec_legit).expect("insertion section légitime");

        // Tenter d'écraser sec-shared-id-1 avec school-sync-1000
        let sec_collision = json!({
            "id": "sec-shared-id-1",
            "school_id": "school-sync-1000",
            "name": "Section Hostile",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let res = upsert_entity(&conn, "sections", &sec_collision);
        assert!(
            res.is_err(),
            "La collision d'ID inter-écoles sur sections doit être rejetée"
        );
        let err_msg = res.unwrap_err();
        assert!(
            err_msg.contains("Isolation école violée"),
            "Message attendu : {}",
            err_msg
        );

        // Vérifier que la section originale est restée intacte
        let owner: String = conn
            .query_row(
                "SELECT school_id FROM sections WHERE id = 'sec-shared-id-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(owner, "school-sync-1");
    }

    #[test]
    fn test_upsert_missing_parent_rejected() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        // Level avec section_id inexistant
        let lev_orphan = json!({
            "id": "lev-orphan-1",
            "school_id": "school-sync-1",
            "section_id": "sec-non-existent",
            "name": "Niveau Orphelin",
            "level_order": 1,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let res_lev = upsert_entity(&conn, "levels", &lev_orphan);
        assert!(
            res_lev.is_err(),
            "Level sans parent existant doit être rejeté"
        );
        assert!(res_lev.unwrap_err().contains("introuvable localement"));

        // Series avec level_id inexistant
        let ser_orphan = json!({
            "id": "ser-orphan-1",
            "school_id": "school-sync-1",
            "level_id": "lev-non-existent",
            "name": "Série Orpheline",
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let res_ser = upsert_entity(&conn, "series", &ser_orphan);
        assert!(
            res_ser.is_err(),
            "Series sans parent existant doit être rejeté"
        );
        assert!(res_ser.unwrap_err().contains("introuvable localement"));
    }

    #[test]
    fn test_soft_delete_cross_school_rejected() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        // Créer une section pour school-sync-1
        conn.execute("INSERT INTO sections (id, school_id, name) VALUES ('sec-safe-1', 'school-sync-1', 'Section Protégée')", []).unwrap();

        // 1. Tenter la suppression avec un school_id hostile (école 1000 essaie de supprimer l'entité de l'école 1)
        let res_hostile =
            soft_delete_entity(&conn, "sections", "sec-safe-1", Some("school-sync-1000"));
        assert!(
            res_hostile.is_err(),
            "Suppression avec école hostile doit être rejetée"
        );
        let err_msg = res_hostile.unwrap_err();
        assert!(
            err_msg.contains("Isolation école violée"),
            "Message attendu : {}",
            err_msg
        );

        // 2. Tenter la suppression sans contexte d'école
        let res_no_ctx = soft_delete_entity(&conn, "sections", "sec-safe-1", None);
        assert!(
            res_no_ctx.is_err(),
            "Suppression sans contexte d'école doit être rejetée"
        );
        assert!(res_no_ctx
            .unwrap_err()
            .contains("Contexte d'établissement manquant ou invalide"));

        // 3. Vérifier que l'entité n'a pas été supprimée
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sections WHERE id = 'sec-safe-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "La section originale doit toujours être présente");
    }

    #[test]
    fn test_cross_school_queue_non_blocking() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        // Mutation PENDING pour école A (sections)
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
             VALUES ('m-sec-a', 'school-sync-1', 'sections', 'sec-a', 'INSERT', '{}', 'PENDING')",
            [],
        ).unwrap();

        // Mutation PENDING pour école B (sections)
        // Vérifier que levels pour école B n'est pas bloqué si seule école A a une mutation de sections
        let blockers_b = blocking_parents(&db_path, "levels", Some("school-sync-1000"));
        assert!(
            blockers_b.is_empty(),
            "Ecole B ne doit pas être bloquée par la mutation sections de l'école A"
        );

        // Mais école A est bien bloquée pour son propre level
        let blockers_a = blocking_parents(&db_path, "levels", Some("school-sync-1"));
        assert_eq!(
            blockers_a,
            vec!["sections".to_string()],
            "Ecole A doit être bloquée par sa propre mutation sections"
        );
    }

    #[test]
    fn test_prevent_simultaneous_sync_cycles() {
        let (_guard, db_path) = setup_test_db();
        ensure_sync_state(&db_path);

        let rt = Runtime::new().unwrap();
        rt.block_on(async {
            // Verrouiller manuellement le mutex pour simuler un cycle déjà en cours
            let lock_guard = SYNC_RUN_MUTEX.try_lock();
            assert!(lock_guard.is_ok(), "Le verrou initial doit être disponible");

            // Tenter un second cycle simultané : doit retourner immédiatement sans bloquer ni crash
            let status = run_manual_sync(db_path.clone()).await;
            assert!(status.is_ok(), "Le déclenchement concurrent doit retourner l'état sans erreur");
            
            // Relâcher le verrou
            drop(lock_guard);
            assert!(SYNC_RUN_MUTEX.try_lock().is_ok(), "Le verrou doit être à nouveau disponible");
        });
    }

    #[test]
    fn test_jwt_expiration_preserves_mutations_and_payloads() {
        let (_guard, db_path) = setup_test_db();
        ensure_sync_state(&db_path);
        let conn = Connection::open(&db_path).unwrap();

        let original_payload = json!({
            "id": "student-stable-1",
            "school_id": "school-sync-1",
            "first_name": "Kouamé",
            "last_name": "Aya"
        });

        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status, attempt_count)
             VALUES ('mut-stable-jwt-1', 'school-sync-1', 'students', 'student-stable-1', 'INSERT', ?1, 'PENDING', 0)",
            rusqlite::params![original_payload.to_string()],
        ).unwrap();

        // Serveur mock simulant un retour 401 Unauthorized (JWT expiré)
        let (mock_url, _stop, _handle) = spawn_mock_server(|_line| {
            (401, "{\"message\":\"JWT expired\",\"code\":\"PGRST301\"}".to_string())
        });

        let rt = Runtime::new().unwrap();
        let client = Client::builder().timeout(Duration::from_secs(5)).build().unwrap();

        let out_res = rt.block_on(process_outbox(
            &db_path,
            &client,
            &mock_url,
            "anon-test-key",
            "expired-jwt-token",
        ));

        // Le cycle outbox doit s'arrêter en erreur
        assert!(out_res.is_err(), "process_outbox doit échouer sur 401");
        let err_msg = out_res.unwrap_err();
        assert!(err_msg.contains("401") || err_msg.contains("expirée"), "Message d'erreur attendu : {}", err_msg);

        // Vérifier la conservation stricte des mutations PENDING et de leur payload
        let (status, attempt_count, payload_after, id_after): (String, i64, String, String) = conn.query_row(
            "SELECT status, attempt_count, payload, id FROM pending_mutations WHERE id = 'mut-stable-jwt-1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ).unwrap();

        assert_eq!(status, "PENDING", "La mutation doit RESTER PENDING et non FAILED");
        assert_eq!(attempt_count, 0, "attempt_count ne doit PAS être incrémenté lors d'un 401");
        assert_eq!(id_after, "mut-stable-jwt-1", "L'identifiant stable doit être préservé");
        assert_eq!(payload_after, original_payload.to_string(), "Le payload original doit être strictement intact");
    }

    #[test]
    fn test_conflict_resolution_and_idempotence() {
        let (_guard, db_path) = setup_test_db();
        ensure_sync_state(&db_path);
        let conn = Connection::open(&db_path).unwrap();

        // 1. Mutation locale récente (LocalWins)
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status, created_at)
             VALUES ('mut-local-newer', 'school-sync-1', 'sections', 'sec-conf-1', 'UPDATE', '{}', 'PENDING', '2026-11-20T12:00:00Z')",
            [],
        ).unwrap();

        let remote_older = json!({
            "id": "sec-conf-1",
            "school_id": "school-sync-1",
            "name": "Ancien nom",
            "updated_at": "2026-11-20T11:00:00Z"
        });

        let resolution = check_and_resolve_conflict(&conn, "sections", "sec-conf-1", &remote_older);
        assert!(matches!(resolution, ConflictResolution::LocalWins), "Le local plus récent doit l'emporter");

        // 2. Mutation locale plus ancienne (RemoteWins)
        let remote_newer = json!({
            "id": "sec-conf-1",
            "school_id": "school-sync-1",
            "name": "Nouveau nom distant",
            "updated_at": "2026-11-20T13:00:00Z"
        });

        let resolution2 = check_and_resolve_conflict(&conn, "sections", "sec-conf-1", &remote_newer);
        assert!(matches!(resolution2, ConflictResolution::RemoteWins), "Le distant plus récent doit l'emporter");
    }

    #[test]
    fn test_direction_full_initial_sync_imports_all_modules_from_supabase() {
        let (_guard, db_path) = setup_test_db();
        let school_id = "school-dir-sync";
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute("DELETE FROM sync_inbox", []).unwrap();
            conn.execute("DELETE FROM sync_state", []).unwrap();
            conn.execute("DELETE FROM academic_years", []).unwrap();
            conn.execute("DELETE FROM schools", []).unwrap();
            conn.execute(
                "INSERT INTO schools (id, name, status) VALUES (?1, 'Placeholder', 'ACTIVE')",
                rusqlite::params![school_id],
            )
            .unwrap();
        }
        ensure_sync_state(&db_path);

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(move |line| {
            if line.contains("/rest/v1/schools") {
                (
                    200,
                    json!([{
                        "id": "school-dir-sync",
                        "name": "COLLEGE SAINT LOUIS",
                        "short_name": "CSL",
                        "city": "Lomé",
                        "country": "Togo",
                        "currency": "XOF",
                        "head_name": "M. Directeur",
                        "registration_number": "REG-2026-01",
                        "status": "ACTIVE",
                        "updated_at": "2026-11-28T09:00:00Z"
                    }])
                    .to_string(),
                )
            } else if line.contains("/rest/v1/sections") {
                (200, json!([{"id":"sec-dir-1","school_id":"school-dir-sync","name":"Collège","updated_at":"2026-11-28T09:01:00Z"}]).to_string())
            } else if line.contains("/rest/v1/levels") {
                (200, json!([{"id":"lvl-dir-1","school_id":"school-dir-sync","section_id":"sec-dir-1","name":"6ème","level_order":1,"updated_at":"2026-11-28T09:02:00Z"}]).to_string())
            } else if line.contains("/rest/v1/series") {
                (200, json!([{"id":"ser-dir-1","school_id":"school-dir-sync","level_id":"lvl-dir-1","name":"Général","updated_at":"2026-11-28T09:03:00Z"}]).to_string())
            } else if line.contains("/rest/v1/academic_years") {
                (200, json!([{"id":"ay-dir-1","school_id":"school-dir-sync","name":"2026-2027","start_date":"2026-09-01","end_date":"2027-06-30","status":"ACTIVE","is_current":true,"updated_at":"2026-11-28T09:04:00Z"}]).to_string())
            } else if line.contains("/rest/v1/classes") {
                (200, json!([{"id":"cls-dir-1","school_id":"school-dir-sync","academic_year_id":"ay-dir-1","name":"6ème A","level":"6ème","level_id":"lvl-dir-1","series_id":"ser-dir-1","updated_at":"2026-11-28T09:05:00Z"}]).to_string())
            } else if line.contains("/rest/v1/students") {
                (200, json!([{"id":"stu-dir-1","school_id":"school-dir-sync","first_name":"Afi","last_name":"Mensah","gender":"F","matricule":"MAT-001","parent_name":"Kofi Mensah","updated_at":"2026-11-28T09:06:00Z"}]).to_string())
            } else if line.contains("/rest/v1/enrollments") {
                (200, json!([{"id":"enr-dir-1","school_id":"school-dir-sync","academic_year_id":"ay-dir-1","student_id":"stu-dir-1","class_id":"cls-dir-1","enrollment_number":"ENR-001","enrollment_type":"NEW","status":"ACTIVE","updated_at":"2026-11-28T09:07:00Z"}]).to_string())
            } else if line.contains("/rest/v1/fee_structures") {
                (200, json!([{"id":"fee-dir-1","school_id":"school-dir-sync","academic_year_id":"ay-dir-1","name":"Scolarité Annuelle","amount":5000000,"fee_type":"SCOLARITE","applies_to":"ALL","is_mandatory":true,"created_at":"2026-11-28T09:08:00Z","updated_at":"2026-11-28T09:08:00Z"}]).to_string())
            } else if line.contains("/rest/v1/payments") {
                (200, json!([{"id":"pay-dir-1","school_id":"school-dir-sync","academic_year_id":"ay-dir-1","enrollment_id":"enr-dir-1","student_id":"stu-dir-1","fee_structure_id":"fee-dir-1","amount":2500000,"payment_date":"2026-11-28","payment_method":"ESPECES","receipt_number":"REC-2026-0001","recorded_by":"direction@csl.tg","status":"VALID","created_at":"2026-11-28T09:09:00Z","updated_at":"2026-11-28T09:09:00Z"}]).to_string())
            } else {
                (200, "[]".to_string())
            }
        });

        let client = Client::new();
        let res = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon", "jwt").await
        });
        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();

        assert!(res.is_ok(), "La sync initiale complète Direction doit réussir: {:?}", res);

        let conn = Connection::open(&db_path).unwrap();
        let (school_name, head_name, reg_num): (String, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT name, head_name, registration_number FROM schools WHERE id = ?1",
                rusqlite::params![school_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(school_name, "COLLEGE SAINT LOUIS");
        assert_eq!(head_name.as_deref(), Some("M. Directeur"));
        assert_eq!(reg_num.as_deref(), Some("REG-2026-01"));

        let year_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM academic_years WHERE school_id = ?1 AND status = 'ACTIVE' AND is_current = 1",
                rusqlite::params![school_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(year_count, 1);

        let (cls_level_id, cls_series_id): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT level_id, series_id FROM classes WHERE id = 'cls-dir-1' AND school_id = ?1",
                rusqlite::params![school_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cls_level_id.as_deref(), Some("lvl-dir-1"));
        assert_eq!(cls_series_id.as_deref(), Some("ser-dir-1"));

        let fee_amount: i64 = conn
            .query_row(
                "SELECT amount FROM fee_structures WHERE id = 'fee-dir-1' AND school_id = ?1",
                rusqlite::params![school_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(fee_amount, 5000000);

        let (pay_amount, pay_receipt, pay_status): (i64, String, String) = conn
            .query_row(
                "SELECT amount, receipt_number, status FROM payments WHERE id = 'pay-dir-1' AND school_id = ?1",
                rusqlite::params![school_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(pay_amount, 2500000);
        assert_eq!(pay_receipt, "REC-2026-0001");
        assert_eq!(pay_status, "VALID");

        // Vérifier que les requêtes financières utilisées par Direction lisent bien les données importées
        let (sum_due, sum_paid): (i64, i64) = conn
            .query_row(
                "SELECT (SELECT COALESCE(SUM(amount),0) FROM fee_structures WHERE school_id = ?1 AND academic_year_id = 'ay-dir-1'),
                        (SELECT COALESCE(SUM(amount),0) FROM payments WHERE school_id = ?1 AND academic_year_id = 'ay-dir-1' AND status = 'VALID')",
                rusqlite::params![school_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(sum_due, 5000000);
        assert_eq!(sum_paid, 2500000);

        let status = get_sync_status_internal(&db_path).unwrap();
        assert_eq!(status.inbox_pending, 0);
        assert!(status.last_error.is_none());
    }

    #[test]
    fn test_fee_structures_and_payments_receive_update_no_duplicates() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO students (id, school_id, first_name, last_name) VALUES ('stu-fin-1', 'school-sync-1', 'Koffi', 'Doe')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO classes (id, school_id, academic_year_id, name, level) VALUES ('cls-fin-1', 'school-sync-1', 'ay-1', '5ème A', '5ème')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO enrollments (id, school_id, academic_year_id, student_id, class_id, enrollment_type, status) VALUES ('enr-fin-1', 'school-sync-1', 'ay-1', 'stu-fin-1', 'cls-fin-1', 'NEW', 'ACTIVE')",
            [],
        )
        .unwrap();

        let fee_v1 = json!({
            "id": "fee-upd-1",
            "school_id": "school-sync-1",
            "academic_year_id": "ay-1",
            "name": "Inscription",
            "amount": 1500000,
            "fee_type": "INSCRIPTION",
            "applies_to": "ALL",
            "is_mandatory": true,
            "created_at": "2026-11-20T10:00:00Z",
            "updated_at": "2026-11-20T10:00:00Z"
        });
        let pay_v1 = json!({
            "id": "pay-upd-1",
            "school_id": "school-sync-1",
            "academic_year_id": "ay-1",
            "enrollment_id": "enr-fin-1",
            "student_id": "stu-fin-1",
            "fee_structure_id": "fee-upd-1",
            "amount": 1500000,
            "payment_date": "2026-11-20",
            "payment_method": "MOBILE_MONEY",
            "receipt_number": "REC-100",
            "recorded_by": "compta@school.tg",
            "status": "VALID",
            "created_at": "2026-11-20T10:05:00Z",
            "updated_at": "2026-11-20T10:05:00Z"
        });
        store_inbox_items_result(&db_path, "fee_structures", &[fee_v1]).unwrap();
        store_inbox_items_result(&db_path, "payments", &[pay_v1]).unwrap();
        assert_eq!(apply_inbox_items(&db_path), 0);

        // Mise à jour distante (montant modifié + paiement annulé)
        let fee_v2 = json!({
            "id": "fee-upd-1",
            "school_id": "school-sync-1",
            "academic_year_id": "ay-1",
            "name": "Inscription Révisée",
            "amount": 2000000,
            "fee_type": "INSCRIPTION",
            "applies_to": "ALL",
            "is_mandatory": false,
            "created_at": "2026-11-20T10:00:00Z",
            "updated_at": "2026-11-21T10:00:00Z"
        });
        let pay_v2 = json!({
            "id": "pay-upd-1",
            "school_id": "school-sync-1",
            "academic_year_id": "ay-1",
            "enrollment_id": "enr-fin-1",
            "student_id": "stu-fin-1",
            "fee_structure_id": "fee-upd-1",
            "amount": 1500000,
            "payment_date": "2026-11-20",
            "payment_method": "MOBILE_MONEY",
            "receipt_number": "REC-100",
            "recorded_by": "compta@school.tg",
            "status": "CANCELLED",
            "cancelled_at": "2026-11-21T11:00:00Z",
            "cancel_reason": "Erreur de saisie",
            "created_at": "2026-11-20T10:05:00Z",
            "updated_at": "2026-11-21T11:00:00Z"
        });
        store_inbox_items_result(&db_path, "fee_structures", &[fee_v2]).unwrap();
        store_inbox_items_result(&db_path, "payments", &[pay_v2]).unwrap();
        assert_eq!(apply_inbox_items(&db_path), 0);

        let fee_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM fee_structures WHERE id = 'fee-upd-1'", [], |r| r.get(0))
            .unwrap();
        let (fee_name, fee_amt, fee_mand): (String, i64, i64) = conn
            .query_row(
                "SELECT name, amount, is_mandatory FROM fee_structures WHERE id = 'fee-upd-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(fee_count, 1);
        assert_eq!(fee_name, "Inscription Révisée");
        assert_eq!(fee_amt, 2000000);
        assert_eq!(fee_mand, 0);

        let pay_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM payments WHERE id = 'pay-upd-1'", [], |r| r.get(0))
            .unwrap();
        let (pay_status, cancel_reason): (String, Option<String>) = conn
            .query_row(
                "SELECT status, cancel_reason FROM payments WHERE id = 'pay-upd-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(pay_count, 1);
        assert_eq!(pay_status, "CANCELLED");
        assert_eq!(cancel_reason.as_deref(), Some("Erreur de saisie"));
    }

    #[test]
    fn test_inbox_strict_dependency_order_when_children_received_first() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        // L'absence de `school-ord` avant le batch simule un démarrage réel où
        // `store_inbox_items_result` insère les enregistrements avant l'upsert de `schools`.
        let _ = conn.execute("PRAGMA foreign_keys = OFF", []);
        // des `received_at` inversés : apply_inbox_items doit appliquer l'ordre strict
        // schools → sections → levels → series → academic_years → classes → students → enrollments → fee_structures → payments.
        let ordered_reverse = vec![
            ("in-pay", "payments", "pay-ord-1", "2026-11-01T00:00:01Z", json!({"id":"pay-ord-1","school_id":"school-ord","academic_year_id":"ay-ord-1","enrollment_id":"enr-ord-1","student_id":"stu-ord-1","fee_structure_id":"fee-ord-1","amount":10000,"payment_date":"2026-11-01","payment_method":"ESPECES","receipt_number":"R-ORD-1","recorded_by":"dir","status":"VALID"})),
            ("in-fee", "fee_structures", "fee-ord-1", "2026-11-01T00:00:02Z", json!({"id":"fee-ord-1","school_id":"school-ord","academic_year_id":"ay-ord-1","name":"Frais Ordre","amount":10000,"fee_type":"SCOLARITE","applies_to":"ALL","is_mandatory":true})),
            ("in-enr", "enrollments", "enr-ord-1", "2026-11-01T00:00:03Z", json!({"id":"enr-ord-1","school_id":"school-ord","academic_year_id":"ay-ord-1","student_id":"stu-ord-1","class_id":"cls-ord-1","enrollment_type":"NEW","status":"ACTIVE"})),
            ("in-stu", "students", "stu-ord-1", "2026-11-01T00:00:04Z", json!({"id":"stu-ord-1","school_id":"school-ord","first_name":"Kodjo","last_name":"Toto"})),
            ("in-cls", "classes", "cls-ord-1", "2026-11-01T00:00:05Z", json!({"id":"cls-ord-1","school_id":"school-ord","academic_year_id":"ay-ord-1","name":"3ème A","level":"3ème","level_id":"lvl-ord-1","series_id":"ser-ord-1"})),
            ("in-ay", "academic_years", "ay-ord-1", "2026-11-01T00:00:06Z", json!({"id":"ay-ord-1","school_id":"school-ord","name":"2026-2027","status":"ACTIVE","is_current":true})),
            ("in-ser", "series", "ser-ord-1", "2026-11-01T00:00:07Z", json!({"id":"ser-ord-1","school_id":"school-ord","level_id":"lvl-ord-1","name":"D"})),
            ("in-lvl", "levels", "lvl-ord-1", "2026-11-01T00:00:08Z", json!({"id":"lvl-ord-1","school_id":"school-ord","section_id":"sec-ord-1","name":"3ème","level_order":4})),
            ("in-sec", "sections", "sec-ord-1", "2026-11-01T00:00:09Z", json!({"id":"sec-ord-1","school_id":"school-ord","name":"Collège"})),
            ("in-sch", "schools", "school-ord", "2026-11-01T00:00:10Z", json!({"id":"school-ord","name":"École Ordre Strict","status":"ACTIVE"})),
        ];

        for (in_id, etype, eid, rcv, payload) in ordered_reverse {
            conn.execute(
                "INSERT INTO sync_inbox (id, remote_id, school_id, entity_type, entity_id, operation, payload, status, received_at)
                 VALUES (?1, ?2, 'school-ord', ?3, ?2, 'UPDATE', ?4, 'PENDING', ?5)",
                rusqlite::params![in_id, eid, etype, payload.to_string(), rcv],
            )
            .unwrap();
        }

        let failures = apply_inbox_items(&db_path);
        assert_eq!(failures, 0, "Toutes les entités doivent être appliquées dans l'ordre FK");

        let applied: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_inbox WHERE school_id = 'school-ord' AND status = 'APPLIED'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(applied, 10);
    }

    #[test]
    fn test_independent_entities_not_blocked_by_unrelated_failed_parent() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status, attempt_count, last_error)
             VALUES ('mut-fail-student', 'school-sync-1', 'students', 'stu-bad-1', 'INSERT', '{}', 'FAILED', 5, 'Invalid data')",
            [],
        )
        .unwrap();

        // Une entité sans FK sur `students` (ex: `fee_structures`, `subjects`) ne doit PAS être bloquée
        assert!(
            blocking_parents(&db_path, "fee_structures", Some("school-sync-1")).is_empty(),
            "fee_structures ne doit pas être bloquée par un échec sur students"
        );
        assert!(
            blocking_parents(&db_path, "subjects", Some("school-sync-1")).is_empty(),
            "subjects ne doit pas être bloquée par un échec sur students"
        );

        // En revanche, un enfant FK direct (`enrollments`) doit attendre le parent `students`
        let blockers = blocking_parents(&db_path, "enrollments", Some("school-sync-1"));
        assert!(
            blockers.contains(&"students".to_string()),
            "enrollments doit rester bloqué tant que son parent FK students est en échec"
        );
    }

    #[test]
    fn test_network_error_preserves_attempt_count_and_failed_single_retry_recovers() {
        let (_guard, db_path) = setup_test_db();
        ensure_sync_state(&db_path);
        let conn = Connection::open(&db_path).unwrap();

        // Port TCP fermé -> erreur réseau pure : attempt_count ne doit pas être consommé
        let dead_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = dead_listener.local_addr().unwrap().port();
        drop(dead_listener);
        let dead_url = format!("http://127.0.0.1:{}", dead_port);

        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status, attempt_count)
             VALUES ('mut-net-1', 'school-sync-1', 'sections', 'sec-net-1', 'INSERT',
                     '{\"id\":\"sec-net-1\",\"school_id\":\"school-sync-1\",\"name\":\"Primaire\"}', 'PENDING', 0)",
            [],
        )
        .unwrap();

        let rt = Runtime::new().unwrap();
        let client = Client::builder().timeout(Duration::from_secs(2)).build().unwrap();
        let net_res = rt.block_on(process_outbox(&db_path, &client, &dead_url, "anon", "jwt"));
        assert!(net_res.is_err());

        let (st, att): (String, i64) = conn
            .query_row(
                "SELECT status, attempt_count FROM pending_mutations WHERE id = 'mut-net-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(st, "PENDING");
        assert_eq!(att, 0, "Une coupure réseau ne doit jamais consommer attempt_count");

        // Tester ensuite épuisement à 5 tentatives -> passage explicite en FAILED + reprise ciblée
        conn.execute(
            "UPDATE pending_mutations SET attempt_count = 4, last_attempt_at = NULL WHERE id = 'mut-net-1'",
            [],
        )
        .unwrap();

        let (fail_url, stop_fail, handle_fail) = spawn_mock_server(|_| {
            (503, "{\"message\":\"Service unavailable\"}".to_string())
        });
        let _ = rt.block_on(process_outbox(&db_path, &client, &fail_url, "anon", "jwt"));
        stop_fail.store(true, Ordering::Relaxed);
        let _ = handle_fail.join();

        let (st_after_5, att_after_5, err_after_5): (String, i64, Option<String>) = conn
            .query_row(
                "SELECT status, attempt_count, last_error FROM pending_mutations WHERE id = 'mut-net-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(st_after_5, "FAILED", "La 5ème erreur temporaire doit basculer vers FAILED");
        assert_eq!(att_after_5, 5);
        assert!(err_after_5.unwrap_or_default().contains("503"));

        // Reprise ciblée puis succès sur serveur revenu en ligne
        let requeued = retry_single_mutation_internal(&db_path, "mut-net-1").unwrap();
        assert!(requeued);

        let (ok_url, stop_ok, handle_ok) = spawn_mock_server(|_| (200, "[]".to_string()));
        let ok_res = rt.block_on(process_outbox(&db_path, &client, &ok_url, "anon", "jwt"));
        stop_ok.store(true, Ordering::Relaxed);
        let _ = handle_ok.join();
        assert!(ok_res.is_ok(), "Après retry ciblé, la mutation doit réussir: {:?}", ok_res);

        let st_final: String = conn
            .query_row("SELECT status FROM pending_mutations WHERE id = 'mut-net-1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(st_final, "SYNCED");
    }

    #[test]
    fn test_inbox_failure_keeps_cursor_unmoved_and_rejects_unknown_table() {
        let (_guard, db_path) = setup_test_db();
        {
            let conn = Connection::open(&db_path).unwrap();
            let _ = conn.execute("PRAGMA foreign_keys = OFF", []);
            conn.execute("DELETE FROM schools WHERE id != 'school-sync-1'", []).unwrap();
            conn.execute(
                "INSERT INTO sync_inbox (id, remote_id, school_id, entity_type, entity_id, operation, payload, status)
                 VALUES ('in-unk-1', 'unk-1', 'school-sync-1', 'non_existent_table', 'unk-1', 'UPDATE', '{\"id\":\"unk-1\"}', 'PENDING')",
                [],
            )
            .unwrap();
        }
        ensure_sync_state(&db_path);

        let failures = apply_inbox_items(&db_path);
        assert_eq!(failures, 1, "Une table inconnue ne doit jamais être considérée appliquée");

        let conn = Connection::open(&db_path).unwrap();
        let (st, err_msg): (String, Option<String>) = conn
            .query_row(
                "SELECT status, error_message FROM sync_inbox WHERE id = 'in-unk-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(st, "FAILED");
        assert!(err_msg.unwrap_or_default().contains("non supportée"));

        // Nettoyer la ligne inconnue, puis vérifier que HTTP 500 sur une table bloque l'avancée du curseur
        conn.execute("DELETE FROM sync_inbox", []).unwrap();
        let (mock_url, stop_flag, server_handle) = spawn_mock_server(|line| {
            if line.contains("/rest/v1/payments") {
                (500, "{\"message\":\"Internal Server Error\"}".to_string())
            } else {
                (200, "[]".to_string())
            }
        });
        let client = Client::new();
        let res = Runtime::new().unwrap().block_on(async {
            process_inbox(&db_path, &client, &mock_url, "anon", "jwt").await
        });
        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();

        assert!(res.is_err(), "Un échec sur /rest/v1/payments doit retourner Err et ne pas avancer le curseur");
        assert!(
            load_inbound_cursor_for_school(&db_path, Some("school-sync-1")).is_none(),
            "Le curseur entrant ne doit pas avancer tant que toutes les tables n'ont pas réussi"
        );
    }

    #[test]
    fn test_conflict_local_wins_during_apply_inbox_items() {
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();

        // État local modifié hors ligne plus récent
        conn.execute(
            "INSERT INTO fee_structures (id, school_id, academic_year_id, name, amount, fee_type, applies_to, is_mandatory, created_at, updated_at)
             VALUES ('fee-conf-1', 'school-sync-1', 'ay-1', 'Tarif Local Prioritaire', 3000000, 'SCOLARITE', 'ALL', 1, '2026-11-28T10:00:00Z', '2099-01-01T12:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status, created_at)
             VALUES ('mut-conf-fee-1', 'school-sync-1', 'fee_structures', 'fee-conf-1', 'UPDATE', '{}', 'PENDING', '2099-01-01T12:00:00Z')",
            [],
        )
        .unwrap();

        let remote_older = json!({
            "id": "fee-conf-1",
            "school_id": "school-sync-1",
            "academic_year_id": "ay-1",
            "name": "Ancien Tarif Cloud",
            "amount": 1000000,
            "fee_type": "SCOLARITE",
            "applies_to": "ALL",
            "is_mandatory": true,
            "created_at": "2026-01-01T08:00:00Z",
            "updated_at": "2026-01-01T09:00:00Z"
        });
        store_inbox_items_result(&db_path, "fee_structures", &[remote_older]).unwrap();
        assert_eq!(apply_inbox_items(&db_path), 0);

        let (name, amount): (String, i64) = conn
            .query_row(
                "SELECT name, amount FROM fee_structures WHERE id = 'fee-conf-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(name, "Tarif Local Prioritaire");
        assert_eq!(amount, 3000000);
    }

    #[test]
    fn test_multi_school_cursor_isolation_never_inherits_global_or_other_school() {
        let (_guard, db_path) = setup_test_db();
        ensure_sync_state(&db_path);

        // École 1 synchronisée
        save_inbound_cursor_for_school(&db_path, Some("school-1"), "2026-11-28T10:00:00Z");
        // Également définir un curseur sur SYNC_STATE_ID global
        save_inbound_cursor_for_school(&db_path, None, "2026-11-28T12:00:00Z");

        assert_eq!(
            load_inbound_cursor_for_school(&db_path, Some("school-1")).as_deref(),
            Some("2026-11-28T10:00:00Z")
        );
        // Une deuxième école sur le même ordinateur ne doit JAMAIS hériter du curseur global ou d'une autre école
        assert!(
            load_inbound_cursor_for_school(&db_path, Some("school-sync-1")).is_none(),
            "Une nouvelle école doit démarrer sans curseur pour effectuer une sync initiale complète"
        );
    }

    #[test]
    fn test_outbound_strips_school_id_for_enrollment_history() {
        let raw_hist = json!({
            "id": "hist-1",
            "school_id": "school-sync-1",
            "enrollment_id": "enr-1",
            "student_id": "stu-1",
            "academic_year_id": "ay-1",
            "reason": "NEW",
            "changed_at": "2026-12-02T10:00:00Z"
        });
        let sanitized = sanitize_outbox_payload("enrollment_history", &raw_hist);
        assert!(sanitized.get("school_id").is_none());
        assert_eq!(sanitized["enrollment_id"], "enr-1");

        // Les autres tables conservent bien leur school_id
        let raw_student = json!({
            "id": "stu-1",
            "school_id": "school-sync-1",
            "first_name": "Kossi"
        });
        let untouched = sanitize_outbox_payload("students", &raw_student);
        assert_eq!(untouched["school_id"], "school-sync-1");

        // Vérifier que les anciennes mutations FAILED rejouées passent quand school_id est retiré
        let (_guard, db_path) = setup_test_db();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status, attempt_count)
             VALUES ('mut-hist-1', 'school-sync-1', 'enrollment_history', 'hist-1', 'INSERT', ?1, 'FAILED', 1)",
            rusqlite::params![raw_hist.to_string()],
        )
        .unwrap();
        assert_eq!(reset_exhausted_mutations(&db_path), 1);

        let (mock_url, stop_flag, server_handle) = spawn_mock_server(|req| {
            if req.contains("/rest/v1/enrollment_history") && !req.contains("school_id") {
                (201, "{}".to_string())
            } else {
                (400, "{\"message\":\"school_id ne doit pas être envoyé\"}".to_string())
            }
        });
        let client = Client::new();
        let res = Runtime::new().unwrap().block_on(async {
            process_outbox(&db_path, &client, &mock_url, "anon", "jwt").await
        });
        stop_flag.store(true, Ordering::Relaxed);
        let _ = server_handle.join();

        assert!(res.is_ok(), "Outbox doit réussir après nettoyage : {:?}", res);
        let status: String = conn
            .query_row(
                "SELECT status FROM pending_mutations WHERE id = 'mut-hist-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "SYNCED");
    }
}
