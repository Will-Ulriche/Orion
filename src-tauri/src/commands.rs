use crate::models::AcademicYear;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use sysinfo::System;
use tauri::Manager;
use tauri::State;

#[derive(Serialize, Deserialize)]
pub struct DeviceInfo {
    pub identifier: String,
    pub name: String,
    pub platform: String,
}

// SyncStatus est défini dans sync.rs — on réexporte pour la compatibilité
pub use crate::sync::{InboxConflict, PendingMutation, SyncStatus};

// Structure d'état pour conserver la connexion SQLite
pub struct DbState(pub Mutex<Connection>);

// Helper pour enregistrer une mutation dans l'outbox
pub fn record_mutation(
    conn: &Connection,
    school_id: &str,
    entity_type: &str,
    entity_id: &str,
    operation: &str,
    payload: &serde_json::Value,
) -> Result<(), String> {
    let mutation_id = uuid::Uuid::new_v4().to_string();
    let payload_str = payload.to_string();
    conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'PENDING')",
        rusqlite::params![mutation_id, school_id, entity_type, entity_id, operation, payload_str],
    ).map_err(|e| format!("Erreur lors de l'enregistrement de la mutation: {}", e))?;
    Ok(())
}

// Colonnes présentes côté Supabase pour chaque entité synchronisée.
// Toute colonne locale absente de cette liste est écartée du payload : PostgREST
// rejette une requête dès qu'une colonne inconnue y figure.
const REMOTE_COLUMNS: &[(&str, &[&str])] = &[
    (
        "schools",
        &[
            "id",
            "name",
            "short_name",
            "logo_url",
            "stamp_url",
            "signature_url",
            "address",
            "city",
            "country",
            "phone_primary",
            "phone_secondary",
            "email",
            "website",
            "currency",
            "timezone",
            "ministry_name",
            "head_title",
            "head_name",
            "slogan",
            "registration_number",
            "updated_at",
        ],
    ),
    (
        "academic_years",
        &[
            "id",
            "school_id",
            "name",
            "start_date",
            "end_date",
            "status",
            "is_current",
            "closed_at",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "classes",
        &[
            "id",
            "school_id",
            "academic_year_id",
            "name",
            "level",
            "level_id",
            "series_id",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "staff",
        &[
            "id",
            "school_id",
            "matricule",
            "nom",
            "prenoms",
            "sexe",
            "date_naissance",
            "lieu_naissance",
            "nationalite",
            "photo_url",
            "situation_matrimoniale",
            "nombre_enfants",
            "telephone_principal",
            "telephone_secondaire",
            "email",
            "adresse",
            "region",
            "prefecture",
            "commune",
            "quartier",
            "urgence_nom",
            "urgence_telephone",
            "type_personnel",
            "fonction",
            "statut_professionnel",
            "matricule_professionnel",
            "categorie",
            "grade",
            "classe_grade",
            "echelon",
            "indice",
            "diplome_academique",
            "diplome_professionnel",
            "specialite",
            "date_recrutement",
            "date_entree_fonction_pub",
            "etablissement",
            "annee_scolaire_id",
            "fonction_etablissement",
            "decision_affectation_num",
            "date_affectation",
            "date_prise_service",
            "date_arrivee_region",
            "date_arrivee_etablissement",
            "ancien_etablissement",
            "service_direction",
            "matiere_principale",
            "matieres_secondaires",
            "classes_principales",
            "volume_horaire_hebdo",
            "est_prof_principal",
            "est_responsable_classe",
            "heures_prevues",
            "heures_effectuees",
            "statut_administratif",
            "date_debut_conge",
            "date_fin_conge",
            "date_disponibilite",
            "date_mutation",
            "date_suspension",
            "date_retraite",
            "date_depart",
            "motif_depart",
            "observations",
            "est_actif",
            "created_by",
            "updated_by",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "students",
        &[
            "id",
            "school_id",
            "first_name",
            "last_name",
            "birth_date",
            "gender",
            "photo_url",
            "matricule",
            "address",
            "phone",
            "parent_name",
            "parent_phone",
            "parent_email",
            "blood_type",
            "medical_notes",
            "birth_place",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "enrollments",
        &[
            "id",
            "school_id",
            "academic_year_id",
            "student_id",
            "class_id",
            "enrollment_number",
            "enrollment_date",
            "status",
            "enrollment_type",
            "previous_class_id",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "fee_structures",
        &[
            "id",
            "school_id",
            "academic_year_id",
            "name",
            "amount",
            "fee_type",
            "applies_to",
            "class_id",
            "level",
            "due_date",
            "is_mandatory",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "payments",
        &[
            "id",
            "school_id",
            "academic_year_id",
            "enrollment_id",
            "student_id",
            "fee_structure_id",
            "amount",
            "payment_date",
            "payment_method",
            "reference",
            "receipt_number",
            "notes",
            "recorded_by",
            "status",
            "cancelled_at",
            "cancel_reason",
            "created_at",
            "updated_at",
        ],
    ),
    // Session 5 — Module pédagogique
    (
        "subjects",
        &[
            "id",
            "school_id",
            "name",
            "code",
            "color",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "grade_types",
        &[
            "id",
            "school_id",
            "name",
            "max_score",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "grading_periods",
        &[
            "id",
            "school_id",
            "academic_year_id",
            "class_id",
            "name",
            "period_order",
            "start_date",
            "end_date",
            "is_active",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "class_subjects",
        &[
            "id",
            "school_id",
            "academic_year_id",
            "class_id",
            "subject_id",
            "teacher_id",
            "coefficient",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "teacher_assignments",
        &[
            "id",
            "school_id",
            "academic_year_id",
            "teacher_id",
            "class_subject_id",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "grades",
        &[
            "id",
            "school_id",
            "academic_year_id",
            "enrollment_id",
            "student_id",
            "class_subject_id",
            "grading_period_id",
            "grade_type_id",
            "score",
            "max_score",
            "evaluation_date",
            "notes",
            "recorded_by",
            "is_absent",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "timetable_slots",
        &[
            "id",
            "school_id",
            "academic_year_id",
            "class_id",
            "day_of_week",
            "slot_index",
            "subject_id",
            "created_at",
            "updated_at",
        ],
    ),
    // Structure pédagogique étendue
    (
        "sections",
        &["id", "school_id", "name", "created_at", "updated_at"],
    ),
    (
        "levels",
        &[
            "id",
            "school_id",
            "section_id",
            "name",
            "level_order",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "series",
        &[
            "id",
            "school_id",
            "level_id",
            "name",
            "created_at",
            "updated_at",
        ],
    ),
    // Session 6 — Module bibliothèque
    (
        "library_categories",
        &[
            "id",
            "school_id",
            "name",
            "code",
            "description",
            "color",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "library_books",
        &[
            "id",
            "school_id",
            "category_id",
            "isbn",
            "title",
            "author",
            "publisher",
            "publication_year",
            "language",
            "edition",
            "pages",
            "description",
            "shelf_location",
            "is_reference",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "library_copies",
        &[
            "id",
            "school_id",
            "book_id",
            "inventory_code",
            "barcode",
            "status",
            "condition",
            "acquisition_date",
            "acquisition_source",
            "price",
            "location",
            "notes",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "library_readers",
        &[
            "id",
            "school_id",
            "reader_type",
            "student_id",
            "staff_id",
            "full_name",
            "email",
            "phone",
            "card_number",
            "class_name",
            "max_loans",
            "status",
            "registered_at",
            "expires_at",
            "notes",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "library_loans",
        &[
            "id",
            "school_id",
            "copy_id",
            "reader_id",
            "book_id",
            "loan_date",
            "due_date",
            "returned_at",
            "status",
            "loan_condition",
            "notes",
            "created_by",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "library_returns",
        &[
            "id",
            "school_id",
            "loan_id",
            "copy_id",
            "reader_id",
            "returned_at",
            "loan_condition",
            "late_days",
            "fine_amount",
            "remarks",
            "handled_by",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "library_penalties",
        &[
            "id",
            "school_id",
            "reader_id",
            "loan_id",
            "penalty_type",
            "amount",
            "days_late",
            "description",
            "status",
            "paid_at",
            "created_at",
            "updated_at",
        ],
    ),
    (
        "library_reservations",
        &[
            "id",
            "school_id",
            "book_id",
            "reader_id",
            "reserved_at",
            "available_at",
            "expires_at",
            "status",
            "queue_position",
            "notified_at",
            "fulfilled_at",
            "loan_id",
            "notes",
            "created_at",
            "updated_at",
        ],
    ),
];

// Colonnes booléennes : SQLite les range en 0/1, PostgreSQL attend true/false.
const BOOLEAN_COLUMNS: &[&str] = &[
    "is_current",
    "is_mandatory",
    "is_active",
    "is_absent",
    "is_reference",
    "est_prof_principal",
    "est_responsable_classe",
    "est_actif",
];

/// Convertit une valeur SQLite en JSON, en honorant le type booléen attendu.
fn column_to_json(
    row: &rusqlite::Row,
    idx: usize,
    as_bool: bool,
) -> rusqlite::Result<serde_json::Value> {
    Ok(match row.get_ref(idx)? {
        rusqlite::types::ValueRef::Null => serde_json::Value::Null,
        rusqlite::types::ValueRef::Integer(i) => {
            if as_bool {
                serde_json::Value::Bool(i != 0)
            } else {
                serde_json::Value::from(i)
            }
        }
        rusqlite::types::ValueRef::Real(f) => serde_json::Value::from(f),
        rusqlite::types::ValueRef::Text(t) => {
            serde_json::Value::from(String::from_utf8_lossy(t).into_owned())
        }
        rusqlite::types::ValueRef::Blob(_) => serde_json::Value::Null,
    })
}

fn local_columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", table))?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// Sérialise une ligne locale en payload prêt pour PostgREST, limité aux
/// colonnes que la table distante connaît.
fn remote_payload(conn: &Connection, table: &str, id: &str) -> Result<serde_json::Value, String> {
    let remote = REMOTE_COLUMNS
        .iter()
        .find(|(t, _)| *t == table)
        .map(|(_, cols)| *cols)
        .ok_or_else(|| format!("Table non synchronisable : {}", table))?;

    let local = local_columns(conn, table).map_err(|e| e.to_string())?;
    let selected: Vec<&str> = remote
        .iter()
        .copied()
        .filter(|c| local.iter().any(|l| l == c))
        .collect();

    let sql = format!(
        "SELECT {} FROM {} WHERE id = ?1",
        selected.join(", "),
        table
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let cols = selected.clone();
    let mut rows = stmt
        .query_map(rusqlite::params![id], |row| {
            let mut map = serde_json::Map::new();
            for (i, col) in cols.iter().enumerate() {
                map.insert(
                    (*col).to_string(),
                    column_to_json(row, i, BOOLEAN_COLUMNS.contains(col))?,
                );
            }
            Ok(serde_json::Value::Object(map))
        })
        .map_err(|e| e.to_string())?;

    match rows.next() {
        Some(row) => row.map_err(|e| e.to_string()),
        None => Err(format!("Ligne introuvable dans {} : {}", table, id)),
    }
}

/// Met une entité locale en file d'attente pour Supabase.
pub(crate) fn enqueue_entity(conn: &Connection, table: &str, school_id: &str, id: &str) {
    if let Ok(payload) = remote_payload(conn, table, id) {
        // `UPSERT` est idempotent (`?on_conflict=id`) : rejouer l'envoi d'une
        // entité déjà présente ne provoque pas d'erreur de doublon.
        let _ = record_mutation(conn, school_id, table, id, "UPSERT", &payload);
    }
}

// ──────────────────────────────────────────────
// COMMANDE : Vérification de la base locale
// ──────────────────────────────────────────────
#[tauri::command]
pub fn check_db_status(state: State<'_, DbState>) -> Result<String, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données")?;
    let mut stmt = conn
        .prepare("SELECT count(*) FROM roles")
        .map_err(|e| e.to_string())?;
    let count: i64 = stmt.query_row([], |row| row.get(0)).unwrap_or(0);
    Ok(format!(
        "Base de données active. {} rôles configurés.",
        count
    ))
}

#[cfg(test)]
std::thread_local! {
    static TEST_LICENSE_PUBLIC_KEY_OVERRIDE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static TEST_DEVICE_ID_OVERRIDE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_test_license_public_key_pem(pem: Option<&str>) {
    TEST_LICENSE_PUBLIC_KEY_OVERRIDE.with(|cell| {
        *cell.borrow_mut() = pem.map(|s| s.to_string());
    });
}

#[cfg(test)]
pub(crate) fn set_test_device_identifier(id: Option<&str>) {
    TEST_DEVICE_ID_OVERRIDE.with(|cell| {
        *cell.borrow_mut() = id.map(|s| s.to_string());
    });
}

pub(crate) fn current_device_identifier() -> Result<String, String> {
    #[cfg(test)]
    if let Some(overridden) = TEST_DEVICE_ID_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return Ok(overridden);
    }
    machine_uid::get().map_err(|e| format!("Identifiant machine indisponible : {}", e))
}

#[tauri::command]
pub fn get_device_info() -> Result<DeviceInfo, String> {
    let uid = current_device_identifier()?;
    let host_name = System::host_name().unwrap_or_else(|| "Unknown PC".to_string());
    let os_name = System::name().unwrap_or_else(|| "Unknown OS".to_string());

    Ok(DeviceInfo {
        identifier: uid,
        name: host_name,
        platform: os_name,
    })
}

fn ensure_local_device_quota(
    tx: &rusqlite::Transaction<'_>,
    school_id: &str,
    max_devices: Option<i64>,
    excluded_identifier: Option<&str>,
) -> Result<(), String> {
    let max = max_devices.unwrap_or(1);
    if max < 1 {
        return Err("Quota d'appareils local invalide".to_string());
    }

    let active: i64 = match excluded_identifier {
        Some(identifier) => tx
            .query_row(
                "SELECT COUNT(*) FROM devices
             WHERE school_id = ?1
               AND status = 'ACTIVE'
               AND (deleted_at IS NULL OR deleted_at = 0)
               AND device_identifier <> ?2",
                rusqlite::params![school_id, identifier],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?,
        None => tx
            .query_row(
                "SELECT COUNT(*) FROM devices
             WHERE school_id = ?1
               AND status = 'ACTIVE'
               AND (deleted_at IS NULL OR deleted_at = 0)",
                rusqlite::params![school_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?,
    };

    if active >= max {
        return Err("Limite d'appareils atteinte pour cette licence".to_string());
    }
    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : Enregistrement de l'appareil
// ──────────────────────────────────────────────
fn register_device_conn(
    conn: &mut Connection,
    school_id: Option<String>,
    uid: &str,
    host_name: &str,
    os_name: &str,
) -> Result<String, String> {
    let session = crate::auth_guard::require_authenticated(conn)?;

    if let Some(requested) = school_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if requested != session.school_id {
            return Err("Établissement demandé non autorisé pour cet appareil".to_string());
        }
    }

    let school = session.school_id.clone();
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    let (license_id, max_devices): (String, Option<i64>) = tx
        .query_row(
            "SELECT id, max_devices
             FROM licenses
             WHERE school_id = ?1 AND is_current = 1 AND status = 'ACTIVE'
             LIMIT 1",
            rusqlite::params![school],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| {
            "Aucune licence active enregistrée pour cet établissement : enregistrez d'abord la licence."
                .to_string()
        })?;

    let existing: Option<(String, String, String, Option<i64>)> = tx
        .query_row(
            "SELECT id, school_id, status, deleted_at FROM devices WHERE device_identifier = ?1",
            rusqlite::params![uid],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    match existing {
        Some((device_id, existing_school, status, deleted_at)) => {
            if existing_school != school {
                return Err("Appareil déjà enregistré pour un autre établissement".to_string());
            }
            let is_active = status == "ACTIVE" && deleted_at.unwrap_or(0) == 0;
            if !is_active {
                ensure_local_device_quota(&tx, &school, max_devices, Some(uid))?;
            }
            tx.execute(
                "UPDATE devices
                 SET license_id = ?2,
                     device_name = ?3,
                     platform = ?4,
                     status = 'ACTIVE',
                     deleted_at = NULL,
                     last_seen_at = CURRENT_TIMESTAMP,
                     updated_at = CURRENT_TIMESTAMP
                 WHERE id = ?1",
                rusqlite::params![device_id, license_id, host_name, os_name],
            )
            .map_err(|e| e.to_string())?;
        }
        None => {
            ensure_local_device_quota(&tx, &school, max_devices, None)?;
            let device_id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO devices
                 (id, school_id, license_id, device_identifier, device_name, platform, status, last_seen_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'ACTIVE', CURRENT_TIMESTAMP)",
                rusqlite::params![device_id, school, license_id, uid, host_name, os_name],
            ).map_err(|e| e.to_string())?;
        }
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok("Appareil enregistré".to_string())
}

#[tauri::command]
pub fn register_device(
    state: State<'_, DbState>,
    school_id: Option<String>,
) -> Result<String, String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    let uid = current_device_identifier()?;
    let host_name = System::host_name().unwrap_or_else(|| "Unknown PC".to_string());
    let os_name = System::name().unwrap_or_else(|| "Unknown OS".to_string());
    register_device_conn(&mut conn, school_id, &uid, &host_name, &os_name)
}

// ──────────────────────────────────────────────
// COMMANDE : Vérification du rôle utilisateur (RBAC)
// ──────────────────────────────────────────────
#[tauri::command]
pub fn check_user_role(
    state: State<'_, DbState>,
    user_id: String,
    school_id: String,
    required_role: String,
) -> Result<bool, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    check_user_role_conn(&conn, &user_id, &school_id, &required_role)
}

pub fn check_user_role_conn(
    conn: &rusqlite::Connection,
    user_id: &str,
    school_id: &str,
    required_role: &str,
) -> Result<bool, String> {
    let session = crate::auth_guard::require_authenticated(conn)?;

    if user_id != session.user_id.as_str() {
        return Err("Accès refusé : vous ne pouvez vérifier que vos propres rôles.".to_string());
    }

    let target_school = school_id.trim();
    if target_school.is_empty() {
        return Err("Établissement requis.".to_string());
    }
    if !session.is_super_admin && target_school != session.school_id.as_str() {
        return Err(format!(
            "Accès refusé : vous n'avez pas autorité sur l'établissement '{}'.",
            target_school
        ));
    }

    let status: String = conn
        .query_row(
            "SELECT status FROM users WHERE id = ?1",
            rusqlite::params![session.user_id],
            |row| row.get(0),
        )
        .map_err(|_| "Compte utilisateur introuvable.".to_string())?;
    if status != "ACTIVE" {
        return Err("Compte utilisateur inactif.".to_string());
    }

    let profile_active: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM profiles
                WHERE user_id = ?1 AND school_id = ?2 AND deleted_at IS NULL
             )",
            rusqlite::params![session.user_id, session.school_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !profile_active {
        return Err("Profil utilisateur supprimé ou introuvable.".to_string());
    }

    if session.is_super_admin {
        return Ok(true);
    }

    let role = required_role.trim();
    if role != "SUPER_ADMIN" {
        let is_direction: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles ur
                 JOIN roles r ON ur.role_id = r.id
                 WHERE ur.user_id = ?1 AND ur.school_id = ?2 AND r.name = 'DIRECTION'",
                rusqlite::params![session.user_id, target_school],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|e| e.to_string())?
            > 0;

        if is_direction {
            return Ok(true);
        }
    }

    let has_role: bool = conn
        .query_row(
            "SELECT COUNT(*) FROM user_roles ur
             JOIN roles r ON ur.role_id = r.id
             WHERE ur.user_id = ?1 AND ur.school_id = ?2 AND r.name = ?3",
            rusqlite::params![session.user_id, target_school, role],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|e| e.to_string())?
        > 0;

    Ok(has_role)
}

#[tauri::command]
pub fn get_current_user_roles(
    state: State<'_, DbState>,
    user_id: String,
    school_id: String,
) -> Result<Vec<String>, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    get_current_user_roles_conn(&conn, &user_id, &school_id)
}

/// Implémentation isolée et directement testable de la consultation des rôles.
/// L'identité et l'établissement sont imposés par la session authentifiée :
/// le `user_id` transmis par le frontend doit toujours être celui de la session,
/// tandis que le `school_id` ne peut différer que pour un SUPER_ADMIN authentifié.
pub fn get_current_user_roles_conn(
    conn: &rusqlite::Connection,
    user_id: &str,
    school_id: &str,
) -> Result<Vec<String>, String> {
    let session = crate::auth_guard::get_authenticated_user(conn)
        .map_err(|_| "Action refusée : session non authentifiée ou expirée.".to_string())?;

    if user_id != session.user_id.as_str() {
        return Err("Accès refusé : vous ne pouvez consulter que vos propres rôles.".to_string());
    }

    if !session.is_super_admin && school_id != session.school_id.as_str() {
        return Err(format!(
            "Accès refusé : vous n'avez pas autorité sur l'établissement '{}'.",
            school_id
        ));
    }

    let mut stmt = conn
        .prepare(
            "SELECT r.name FROM user_roles ur
         JOIN roles r ON ur.role_id = r.id
         WHERE ur.user_id = ?1 AND ur.school_id = ?2
         UNION
         SELECT r.name FROM user_roles ur
         JOIN roles r ON ur.role_id = r.id
         WHERE ur.user_id = ?1 AND r.name = 'SUPER_ADMIN'",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(rusqlite::params![user_id, school_id], |row| {
            row.get::<_, String>(0)
        })
        .map_err(|e| e.to_string())?;

    let mut roles = Vec::new();
    for r in rows {
        if let Ok(role_name) = r {
            roles.push(role_name);
        }
    }
    Ok(roles)
}

/// Synchronise localement le rôle d'un utilisateur.
/// Nécessite une session authentifiée valide :
/// - Seul un SUPER_ADMIN peut attribuer le rôle SUPER_ADMIN.
/// - Pour les autres rôles, l'appelant doit être SUPER_ADMIN ou DIRECTION de l'établissement cible.
/// - Les rôles inconnus ne peuvent pas être créés dynamiquement : ils doivent préexister dans `roles`.
#[tauri::command]
pub fn set_local_user_role(
    user_id: String,
    school_id: String,
    role_name: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    set_local_user_role_conn(&conn, &user_id, &school_id, &role_name)
}

/// Implémentation isolée de `set_local_user_role` directement testable sur une connexion SQLite.
pub fn set_local_user_role_conn(
    conn: &rusqlite::Connection,
    user_id: &str,
    school_id: &str,
    role_name: &str,
) -> Result<(), String> {
    let caller = crate::auth_guard::get_authenticated_user(conn)
        .map_err(|_| "Action refusée : session non authentifiée ou expirée.".to_string())?;

    let trimmed_role = role_name.trim();
    if trimmed_role.is_empty() {
        return Err("Le nom de rôle ne peut pas être vide.".to_string());
    }

    let is_target_super_admin = trimmed_role.eq_ignore_ascii_case("SUPER_ADMIN");

    // Contrôle d'autorisation explicite
    if is_target_super_admin {
        // Seul un Super Administrateur authentifié peut attribuer le rôle SUPER_ADMIN
        if !caller.is_super_admin {
            return Err(
                "Action refusée : seul un Super Administrateur peut attribuer le rôle SUPER_ADMIN."
                    .to_string(),
            );
        }
    } else {
        // Pour les autres rôles (DIRECTION, SECRETAIRE, PROFESSEUR, etc.) :
        // L'appelant doit être SUPER_ADMIN (global) ou DIRECTION sur l'établissement cible school_id
        let is_direction_for_school =
            caller.roles.iter().any(|r| r == "DIRECTION") && caller.school_id == school_id;
        if !caller.is_super_admin && !is_direction_for_school {
            return Err("Action refusée : vous n'avez pas l'autorité nécessaire pour attribuer des rôles dans cet établissement.".to_string());
        }
    }

    // Utilisateur cible : doit exister et être actif dans SQLite
    let user_exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM users WHERE id = ?1 AND status = 'ACTIVE'",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if user_exists == 0 {
        return Err("Utilisateur local introuvable ou inactif.".to_string());
    }

    // Résolution stricte du rôle : doit préexister dans la table `roles` (pas de création dynamique)
    let role_id: String = conn
        .query_row(
            "SELECT id FROM roles WHERE UPPER(name) = UPPER(?1)",
            rusqlite::params![trimmed_role],
            |row| row.get(0),
        )
        .map_err(|_| {
            format!(
                "Rôle invalide ou inexistant : '{}'. L'attribution est refusée.",
                trimmed_role
            )
        })?;

    // École & association user_roles : SUPER_ADMIN reste toujours global (school_id IS NULL)
    if is_target_super_admin {
        let link_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles WHERE user_id = ?1 AND role_id = ?2 AND school_id IS NULL",
                rusqlite::params![user_id, role_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;

        if link_exists == 0 {
            let link_id = format!("ur-{}-global-{}", user_id, role_id);
            conn.execute(
                "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES (?1, ?2, NULL, ?3)
                 ON CONFLICT DO NOTHING",
                rusqlite::params![link_id, user_id, role_id],
            )
            .map_err(|e| format!("Erreur attribution rôle: {}", e))?;
        }
    } else {
        let target_school_id = school_id.trim();
        if target_school_id.is_empty() || target_school_id == "school-main" {
            return Err("Identifiant d'établissement obligatoire pour ce rôle.".to_string());
        }

        // École : réutilise si déjà connue, sinon crée un libellé par défaut
        conn.execute(
            "INSERT INTO schools (id, name) VALUES (?1, ?2) ON CONFLICT(id) DO NOTHING",
            rusqlite::params![target_school_id, "École"],
        )
        .map_err(|e| format!("Erreur sync école: {}", e))?;

        // Association user_roles : évite les doublons
        let link_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles WHERE user_id = ?1 AND school_id = ?2 AND role_id = ?3",
                rusqlite::params![user_id, target_school_id, role_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;

        if link_exists == 0 {
            let link_id = format!("ur-{}-{}-{}", user_id, target_school_id, role_id);
            conn.execute(
                "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![link_id, user_id, target_school_id, role_id],
            )
            .map_err(|e| format!("Erreur attribution rôle: {}", e))?;
        }
    }

    Ok(())
}

/// Amorçage contrôlé et atomique du premier Super Administrateur local.
/// Cette fonction opère sous verrou d'écriture SQLite immédiat (TransactionBehavior::Immediate)
/// et ne peut réussir QUE si aucun Super Administrateur n'existe dans la base locale.
/// En cas de concurrence ou d'erreur, un rollback immédiat et automatique est garanti.
pub fn bootstrap_initial_super_admin_conn(
    conn: &mut rusqlite::Connection,
    user_id: &str,
    _school_id: &str,
) -> Result<(), String> {
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Impossible de démarrer la transaction d'amorçage : {}", e))?;

    // 1. Vérification atomique sous verrou exclusif immédiat
    let existing_sa: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             WHERE r.name = 'SUPER_ADMIN'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    if existing_sa > 0 {
        return Err(
            "Amorçage refusé : un Super Administrateur existe déjà dans la base locale."
                .to_string(),
        );
    }

    // 2. Vérification de l'utilisateur actif
    let user_exists: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM users WHERE id = ?1 AND status = 'ACTIVE'",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    if user_exists == 0 {
        return Err("Amorçage refusé : utilisateur local introuvable ou inactif.".to_string());
    }

    // 3. Vérification du rôle dans le référentiel immuable
    let role_id: String = tx
        .query_row(
            "SELECT id FROM roles WHERE name = 'SUPER_ADMIN'",
            [],
            |row| row.get(0),
        )
        .map_err(|_| "Rôle SUPER_ADMIN introuvable dans le référentiel des rôles.".to_string())?;

    // 4. Attribution globale du rôle SUPER_ADMIN sans établissement fictif (school_id = NULL)
    let link_id = format!("ur-{}-global-{}", user_id, role_id);
    tx.execute(
        "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES (?1, ?2, NULL, ?3)
         ON CONFLICT DO NOTHING",
        rusqlite::params![link_id, user_id, role_id],
    )
    .map_err(|e| format!("Erreur attribution amorçage SUPER_ADMIN: {}", e))?;

    // 5. Validation atomique de la transaction
    tx.commit()
        .map_err(|e| format!("Erreur validation transaction amorçage: {}", e))?;

    Ok(())
}

/// Amorçage sécurisé à partir d'une identité cloud vérifiée et autorisée.
/// Vérifie la correspondance stricte de `target_user_id` si renseigné.
pub fn bootstrap_super_admin_with_verified_user(
    conn: &mut rusqlite::Connection,
    verified_user: &crate::auth_guard::CloudAuthUser,
    target_user_id: Option<&str>,
    school_id: &str,
    token: Option<&str>,
) -> Result<String, String> {
    if let Some(target) = target_user_id {
        if target != verified_user.id {
            return Err("Usurpation d'identité détectée : l'identifiant cible ne correspond pas à l'identité authentifiée.".to_string());
        }
    }

    let email = verified_user.email.as_deref().unwrap_or("admin@orion.app");
    conn.execute(
        "INSERT INTO users (id, email, username, status) VALUES (?1, ?2, ?2, 'ACTIVE')
         ON CONFLICT(id) DO UPDATE SET email = excluded.email, status = 'ACTIVE'",
        rusqlite::params![verified_user.id, email],
    )
    .map_err(|e| format!("Erreur création utilisateur local : {}", e))?;

    bootstrap_initial_super_admin_conn(conn, &verified_user.id, school_id)?;

    if let Some(t) = token {
        crate::sync::set_sync_access_token(Some(t.to_string()));
    }
    let _ = crate::auth_guard::establish_local_session(conn, &verified_user.id, school_id);

    Ok(verified_user.id.clone())
}

/// Commande Tauri d'amorçage initial sécurisé du premier SUPER_ADMIN.
/// Exige un jeton Supabase authentique validé par le cloud (Auth + table user_roles PostgreSQL).
/// Aucun secret privé n'est nécessaire sur le poste client.
/// Dès qu'un premier Super Administrateur existe, tout appel ultérieur est irrévocablement rejeté.
#[tauri::command]
pub async fn bootstrap_initial_super_admin(
    token: String,
    school_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let effective_school_id = school_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "school-main")
        .unwrap_or("")
        .to_string();

    // 1. Validation de l'identité et des privilèges auprès du cloud (sans secret maître)
    let auth_user = crate::auth_guard::verify_cloud_super_admin_credentials(&token).await?;

    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données locale".to_string())?;

    // L'identifiant local provient OBLIGATOIREMENT de l'identité validée par le cloud
    let email = auth_user
        .email
        .unwrap_or_else(|| format!("{}@orion.app", &auth_user.id));
    conn.execute(
        "INSERT INTO users (id, email, username, status) VALUES (?1, ?2, ?2, 'ACTIVE')
         ON CONFLICT(id) DO UPDATE SET email = excluded.email, status = 'ACTIVE'",
        rusqlite::params![auth_user.id, email],
    )
    .map_err(|e| format!("Erreur initialisation utilisateur local : {}", e))?;

    // 2. Amorçage atomique immédiat dans la base SQLite locale
    bootstrap_initial_super_admin_conn(&mut *conn, &auth_user.id, &effective_school_id)?;

    // 3. Établir la session locale et stocker le jeton de synchronisation
    crate::sync::set_sync_access_token(Some(token));
    crate::sync::set_sync_school_id(
        (!effective_school_id.is_empty()).then(|| effective_school_id.clone()),
    );
    let _ = crate::auth_guard::establish_local_session(&conn, &auth_user.id, &effective_school_id);

    Ok(())
}

/// Établit la session locale en mémoire Rust pour un utilisateur authentifié auprès de Supabase.
///
/// Flux d'exécution sécurisé (ORI-SEC-01A-FIX3) :
/// 1. Nettoyage préventif strict de toute ancienne session ou jeton en mémoire.
/// 2. Validation d'authenticité et extraction de l'identité via Supabase Auth (GET /auth/v1/user) avec clé publique.
/// 3. Extraction des rôles et des établissements rattachés via PostgREST (GET /rest/v1/user_roles) sous RLS (sec007_user_roles_select_self).
/// 4. Déduction et contrôle de l'école effective :
///    - SUPER_ADMIN : autorité globale sans établissement imposé (chaîne vide en mode global, ou établissement explicitement sélectionné).
///    - Autres rôles (DIRECTION, etc.) : restriction stricte aux établissements autorisés dans user_roles.
/// 5. Transaction SQLite immédiate (users, schools si pertinent, user_roles).
/// 6. Enregistrement de CURRENT_SESSION et émission d'un jeton local de session opaque pour la persistance hors-ligne (lorsqu'un établissement est sélectionné).
#[tauri::command]
pub async fn establish_online_session(
    token: String,
    school_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<LoginProfile, String> {
    // 1. Nettoyage préventif : en cas d'échec ultérieur, aucune session fantôme ne subsiste
    crate::auth_guard::clear_session();
    crate::sync::set_sync_access_token(None);

    let (supabase_url, supabase_anon_key) = crate::sync::get_supabase_config()?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("Erreur création client HTTP : {}", e))?;

    // 2. Vérification d'authenticité et extraction d'identité certifiée par Supabase Auth
    let auth_user = crate::auth_guard::verify_supabase_user_token(
        &supabase_url,
        &supabase_anon_key,
        &token,
        &client,
    )
    .await?;

    // 3. Extraction des autorisations réelles sous contrôle RLS
    let cloud_roles = crate::auth_guard::fetch_cloud_user_roles(
        &supabase_url,
        &supabase_anon_key,
        &auth_user.id,
        &token,
        &client,
    )
    .await?;

    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données locale".to_string())?;

    establish_online_session_conn(
        &mut conn,
        &auth_user,
        &cloud_roles,
        school_id.as_deref(),
        &token,
    )
}

/// Implémentation isolée testable de l'établissement de session en ligne sur une connexion SQLite.
pub fn establish_online_session_conn(
    conn: &mut rusqlite::Connection,
    auth_user: &crate::auth_guard::CloudAuthUser,
    cloud_roles: &[crate::auth_guard::CloudUserRole],
    requested_school_id: Option<&str>,
    token: &str,
) -> Result<LoginProfile, String> {
    // Nettoyer toute ancienne session
    crate::auth_guard::clear_session();
    crate::sync::set_sync_access_token(None);

    let user_id = &auth_user.id;
    let email = auth_user.email.as_deref().unwrap_or("user@orion.app");

    // Vérifier l'état du compte dans SQLite s'il y existe déjà
    let existing_status: Option<String> = conn
        .query_row(
            "SELECT status FROM users WHERE id = ?1",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("Erreur lecture utilisateur : {}", e))?;

    if let Some(ref st) = existing_status {
        if st != "ACTIVE" {
            return Err("Ce compte est suspendu ou inactif dans la base locale.".to_string());
        }
    }

    // Déterminer si l'utilisateur est SUPER_ADMIN — exclusivement d'après les rôles cloud
    // (SEC-VERIFY3-01 : un reliquat SQLite local ne peut pas accorder ce privilège en connexion en ligne)
    let is_super_admin = cloud_roles
        .iter()
        .any(|r| r.role_name.eq_ignore_ascii_case("SUPER_ADMIN"));

    // Déterminer les écoles autorisées — exclusivement d'après les rôles cloud
    // (SEC-VERIFY3-02 : les écoles révoquées dans Supabase ne sont pas réintroduites depuis SQLite)
    let authorized_schools: Vec<String> = cloud_roles
        .iter()
        .filter_map(|r| r.school_id.clone())
        .collect();

    let effective_school_id = if is_super_admin {
        requested_school_id
            .map(|s| s.trim())
            .filter(|s| !s.is_empty() && *s != "school-main")
            .unwrap_or("")
            .to_string()
    } else {
        if authorized_schools.is_empty() {
            return Err("Aucun établissement autorisé n'est associé à ce compte.".to_string());
        }

        if let Some(req) = requested_school_id
            .map(|s| s.trim())
            .filter(|s| !s.is_empty() && *s != "school-main")
        {
            if authorized_schools.iter().any(|s| s == req) {
                req.to_string()
            } else {
                return Err(format!("Accès refusé à l'établissement '{}'.", req));
            }
        } else {
            authorized_schools[0].clone()
        }
    };

    // Transaction SQLite atomique
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Impossible de démarrer la transaction SQLite : {}", e))?;

    // Si une ancienne ligne locale/seed (id != user_id) utilise le même email ou username,
    // vérifier qu'elle n'est pas suspendue puis lever l'ambiguïté UNIQUE avant l'INSERT.
    let email_collision: Option<(String, String)> = tx
        .query_row(
            "SELECT id, status FROM users WHERE LOWER(email) = LOWER(?1) AND id != ?2 LIMIT 1",
            rusqlite::params![email, user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| format!("Erreur lecture collision email : {}", e))?;
    if let Some((old_id, old_status)) = email_collision {
        if old_status != "ACTIVE" {
            return Err("Ce compte est suspendu ou inactif dans la base locale.".to_string());
        }
        tx.execute(
            "UPDATE users SET email = email || '.relinked.' || substr(id, 1, 8), username = NULL WHERE id = ?1",
            rusqlite::params![old_id],
        )
        .map_err(|e| format!("Erreur réassociation utilisateur : {}", e))?;
    }
    let _ = tx.execute(
        "UPDATE users SET username = NULL WHERE LOWER(username) = LOWER(?1) AND id != ?2",
        rusqlite::params![email, user_id],
    );

    tx.execute(
        "INSERT INTO users (id, email, username, status) VALUES (?1, ?2, ?2, 'ACTIVE')
         ON CONFLICT(id) DO UPDATE SET email = excluded.email, status = 'ACTIVE'",
        rusqlite::params![user_id, email],
    )
    .map_err(|e| format!("Erreur synchronisation utilisateur : {}", e))?;

    if !effective_school_id.is_empty() {
        tx.execute(
            "INSERT INTO schools (id, name) VALUES (?1, 'École') ON CONFLICT(id) DO NOTHING",
            rusqlite::params![effective_school_id],
        )
        .map_err(|e| format!("Erreur synchronisation école : {}", e))?;
    }

    // SEC-VERIFY3-03 : Purger les rôles locaux obsolètes avant réinsertion depuis cloud_roles.
    // Garantit qu'aucun rôle révoqué côté Supabase ne persiste dans SQLite après reconnexion.
    tx.execute(
        "DELETE FROM user_roles WHERE user_id = ?1",
        rusqlite::params![user_id],
    )
    .map_err(|e| format!("Erreur purge des anciens rôles locaux : {}", e))?;

    for crole in cloud_roles {
        let role_trimmed = crole.role_name.trim();
        let is_role_sa = role_trimmed.eq_ignore_ascii_case("SUPER_ADMIN");
        let role_id: Option<String> = tx
            .query_row(
                "SELECT id FROM roles WHERE UPPER(name) = UPPER(?1)",
                rusqlite::params![role_trimmed],
                |row| row.get(0),
            )
            .optional()
            .unwrap_or(None);

        if let Some(rid) = role_id {
            if is_role_sa {
                let link_id = format!("ur-{}-global-{}", user_id, rid);
                let _ = tx.execute(
                    "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES (?1, ?2, NULL, ?3)
                     ON CONFLICT DO NOTHING",
                    rusqlite::params![link_id, user_id, rid],
                );
            } else if let Some(target_school) = crole
                .school_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "school-main")
                .or_else(|| {
                    (!effective_school_id.is_empty()).then_some(effective_school_id.as_str())
                })
            {
                let _ = tx.execute(
                    "INSERT INTO schools (id, name) VALUES (?1, 'École') ON CONFLICT(id) DO NOTHING",
                    rusqlite::params![target_school],
                );
                let link_id = format!("ur-{}-{}-{}", user_id, target_school, rid);
                let _ = tx.execute(
                    "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT DO NOTHING",
                    rusqlite::params![link_id, user_id, target_school, rid],
                );
            }
        }
    }

    tx.commit()
        .map_err(|e| format!("Erreur validation transaction locale : {}", e))?;

    // Établir la session locale en mémoire Rust
    crate::sync::set_sync_access_token(Some(token.to_string()));
    crate::sync::set_sync_school_id(
        (!effective_school_id.is_empty()).then(|| effective_school_id.clone()),
    );
    let session = crate::auth_guard::establish_local_session(conn, user_id, &effective_school_id)?;

    // Émettre un jeton de session locale opaque pour la reprise hors-ligne lorsqu'une école réelle est sélectionnée
    let (session_token, session_expires_at) = if !effective_school_id.is_empty() {
        let issued = crate::auth_guard::issue_local_session_token(conn, user_id, &effective_school_id)?;
        (issued.token, issued.expires_at)
    } else {
        (String::new(), 0)
    };

    let (first_name, last_name, role_name): (Option<String>, Option<String>, Option<String>) = conn.query_row(
        "SELECT p.first_name, p.last_name, r.name
         FROM users u
         LEFT JOIN profiles p ON p.user_id = u.id AND (p.school_id = ?2 OR p.school_id IS NULL) AND p.deleted_at IS NULL
         LEFT JOIN user_roles ur ON ur.user_id = u.id AND (ur.school_id = ?2 OR ur.school_id IS NULL)
         LEFT JOIN roles r ON r.id = ur.role_id
         WHERE u.id = ?1
         ORDER BY (p.school_id = ?2) DESC
         LIMIT 1",
        rusqlite::params![user_id, effective_school_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).unwrap_or((None, None, None));

    Ok(LoginProfile {
        user_id: user_id.to_string(),
        email: email.to_string(),
        username: Some(email.to_string()),
        first_name,
        last_name,
        role_name: if session.is_super_admin {
            Some("SUPER_ADMIN".to_string())
        } else {
            role_name
        },
        school_id: effective_school_id,
        session_token,
        session_expires_at,
    })
}

fn current_staff_id_conn(conn: &Connection, user_id: &str, school_id: &str) -> Option<String> {
    let linked_staff_id: Option<String> = conn
        .query_row(
            "SELECT p.staff_id
           FROM profiles p
           JOIN staff s ON s.id = p.staff_id AND s.school_id = p.school_id
          WHERE p.user_id = ?1 AND p.school_id = ?2 AND p.deleted_at IS NULL
          LIMIT 1",
            rusqlite::params![user_id, school_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .unwrap_or(None);

    if linked_staff_id.is_some() {
        return linked_staff_id;
    }

    let email: Option<String> = conn
        .query_row(
            "SELECT email FROM users WHERE id = ?1",
            rusqlite::params![user_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .unwrap_or(None);
    let Some(email) = email else {
        return None;
    };
    if email.trim().is_empty() {
        return None;
    }

    conn.query_row(
        "SELECT id FROM staff
          WHERE school_id = ?1 AND email IS NOT NULL AND lower(email) = lower(?2)
          LIMIT 1",
        rusqlite::params![school_id, email],
        |row| row.get::<_, String>(0),
    )
    .ok()
}

/// Résout l'identifiant professeur autorisé pour une lecture pédagogique.
/// DIRECTION et SECRETAIRE peuvent demander n'importe quel professeur (ou `None`
/// pour l'établissement entier). Les autres acteurs, y compris SUPER_ADMIN sans
/// rôle local explicite, sont strictement limités à leur propre fiche `staff`.
/// Le professeur peut être identifié par son `staff.id` ou par son `users.id`.
fn scoped_pedagogical_teacher_id(
    conn: &Connection,
    session: &crate::auth_guard::SessionUser,
    school_id: &str,
    requested_teacher_id: Option<&str>,
) -> Result<Option<String>, String> {
    let is_school_admin = session
        .roles
        .iter()
        .any(|role| role == "DIRECTION" || role == "SECRETAIRE");
    if is_school_admin {
        return Ok(requested_teacher_id.map(str::to_string));
    }

    let staff_id = current_staff_id_conn(conn, &session.user_id, school_id).ok_or_else(|| {
        "Accès refusé : aucune fiche professeur n'est liée à ce compte.".to_string()
    })?;
    if let Some(requested) = requested_teacher_id {
        if requested != staff_id && requested != session.user_id {
            return Err(
                "Accès refusé : vous ne pouvez consulter que vos propres affectations.".to_string(),
            );
        }
    }
    Ok(Some(staff_id))
}

/// Retourne l'identifiant `staff` correspondant à l'utilisateur connecté.
/// Le lien explicite `profiles.staff_id` est prioritaire ; à défaut, on
/// retombe sur le rapprochement par email (users.email == staff.email).
/// Un professeur ne peut ainsi accéder qu'à ses propres affectations.
#[tauri::command]
pub fn get_current_staff_id(
    state: State<'_, DbState>,
    user_id: String,
    school_id: String,
) -> Result<Option<String>, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    Ok(current_staff_id_conn(&conn, &user_id, &school_id))
}

// ──────────────────────────────────────────────
// COMMANDE : Écriture dans les journaux d'audit
// ──────────────────────────────────────────────
#[tauri::command]
pub fn write_audit_log(
    state: State<'_, DbState>,
    school_id: String,
    user_id: Option<String>,
    device_id: Option<String>,
    action: String,
    entity_type: String,
    entity_id: Option<String>,
    old_data: Option<String>,
    new_data: Option<String>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    let id = uuid::Uuid::new_v4().to_string();

    conn.execute(
        "INSERT INTO audit_logs (id, school_id, user_id, device_id, action, entity_type, entity_id, old_data, new_data)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![id, school_id, user_id, device_id, action, entity_type, entity_id, old_data, new_data],
    ).map_err(|e| e.to_string())?;

    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : État complet du moteur de synchronisation
// ──────────────────────────────────────────────
#[tauri::command]
pub fn get_sync_status(app: tauri::AppHandle) -> Result<SyncStatus, String> {
    // Même source de vérité que `trigger_sync` : la commandelit la base via
    // son propre chemin, sinon l'affichage pouvait diverger du moteur.
    let db_path = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Impossible de trouver le dossier de données : {}", e))?
        .join("orion.sqlite");

    crate::sync::get_sync_status_internal(&db_path)
}

// ──────────────────────────────────────────────
// COMMANDE : Remettre en file les mutations définitivement échouées
// ──────────────────────────────────────────────
#[tauri::command]
pub fn retry_failed_mutations(app: tauri::AppHandle) -> Result<usize, String> {
    let db_path = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Impossible de trouver le dossier de données : {}", e))?
        .join("orion.sqlite");

    crate::sync::retry_failed_mutations_internal(&db_path)
}

#[tauri::command]
pub fn retry_single_mutation(
    mutation_id: String,
    school_id: Option<String>,
    app: tauri::AppHandle,
    state: State<'_, DbState>,
) -> Result<bool, String> {
    {
        let conn = state
            .0
            .lock()
            .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
        let mut_school: Option<String> = conn
            .query_row(
                "SELECT school_id FROM pending_mutations WHERE id = ?1",
                rusqlite::params![mutation_id],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        let target_school = mut_school
            .filter(|s| !s.trim().is_empty())
            .or_else(|| school_id.filter(|s| !s.trim().is_empty()));

        if let Some(sid) = target_school {
            crate::auth_guard::authorize(
                &conn,
                &sid,
                &["DIRECTION", "SECRETAIRE", "COMPTABLE", "BIBLIOTHECAIRE"],
            )?;
        } else {
            crate::auth_guard::require_super_admin(&conn)?;
        }
    }

    let db_path = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Impossible de trouver le dossier de données : {}", e))?
        .join("orion.sqlite");

    crate::sync::retry_single_mutation_internal(&db_path, &mutation_id)
}

/// Liste canonique de tous les types d'entités synchronisables avec Supabase.
/// Cohérente avec `REMOTE_COLUMNS` et `DEPENDENCY_ORDER`.
pub const VALID_SYNC_ENTITY_TYPES: &[&str] = &[
    "schools",
    "academic_years",
    "classes",
    "staff",
    "students",
    "enrollments",
    "enrollment_history",
    "fee_structures",
    "payments",
    // Session 5 — Module pédagogique
    "subjects",
    "grade_types",
    "grading_periods",
    "class_subjects",
    "teacher_assignments",
    "grades",
    "timetable_slots",
    // Structure pédagogique étendue
    "sections",
    "levels",
    "series",
    // Session 6 — Module bibliothèque
    "library_categories",
    "library_books",
    "library_copies",
    "library_readers",
    "library_loans",
    "library_returns",
    "library_penalties",
    "library_reservations",
];

/// Helper pour purger les mutations invalides sur une connexion SQLite.
/// Si un `school_id` est spécifié, la purge est restreinte à cet établissement.
pub(crate) fn purge_invalid_mutations_conn(
    conn: &Connection,
    school_id: Option<&str>,
) -> Result<usize, String> {
    let placeholders = VALID_SYNC_ENTITY_TYPES
        .iter()
        .map(|_| "?")
        .collect::<Vec<_>>()
        .join(", ");
    if let Some(sch) = school_id {
        let sql = format!(
            "DELETE FROM pending_mutations WHERE entity_type NOT IN ({}) AND school_id = ?",
            placeholders
        );
        let mut params: Vec<&dyn rusqlite::ToSql> = VALID_SYNC_ENTITY_TYPES
            .iter()
            .map(|t| t as &dyn rusqlite::ToSql)
            .collect();
        params.push(&sch);
        conn.execute(&sql, params.as_slice())
            .map_err(|e| e.to_string())
    } else {
        let sql = format!(
            "DELETE FROM pending_mutations WHERE entity_type NOT IN ({})",
            placeholders
        );
        let params: Vec<&dyn rusqlite::ToSql> = VALID_SYNC_ENTITY_TYPES
            .iter()
            .map(|t| t as &dyn rusqlite::ToSql)
            .collect();
        conn.execute(&sql, params.as_slice())
            .map_err(|e| e.to_string())
    }
}

// ──────────────────────────────────────────────
// COMMANDE : Purger les mutations invalides (entity_type inconnu)
// ──────────────────────────────────────────────
#[tauri::command]
pub fn purge_invalid_mutations(
    school_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<usize, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::require_super_admin(&conn)?;
    purge_invalid_mutations_conn(&conn, school_id.as_deref())
}

// ──────────────────────────────────────────────
// COMMANDE : Resynchronisation complète (tout l'état local vers le cloud)
// Les entités créées localement avant que l'outbox ne les couvre n'y figurent
// jamais : sans ce rattrapage, leurs enfants restent bloqués par la clé étrangère.
// ──────────────────────────────────────────────
#[tauri::command]
pub fn enqueue_full_resync(school_id: String, state: State<'_, DbState>) -> Result<usize, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SUPER_ADMIN"])?;

    let mut enqueued = 0usize;
    // L'ordre suit les dépendances : année scolaire → classes → élèves → inscriptions.
    for table in ["academic_years", "classes", "students", "enrollments"] {
        let mut stmt = conn
            .prepare(&format!("SELECT id FROM {} WHERE school_id = ?1", table))
            .map_err(|e| e.to_string())?;
        let ids: Vec<String> = stmt
            .query_map(rusqlite::params![school_id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        drop(stmt);

        for id in ids {
            enqueue_entity(&conn, table, &school_id, &id);
            enqueued += 1;
        }
    }

    if let Some(path_str) = conn.path() {
        let db_path = std::path::PathBuf::from(path_str);
        let _ = crate::sync::reset_inbound_cursor(&db_path, Some(&school_id));
    }

    Ok(enqueued)
}

// ──────────────────────────────────────────────
// COMMANDE : Synchronisation manuelle (bouton utilisateur)
// ──────────────────────────────────────────────
async fn accept_sync_token_for_session(user_id: &str, token: &str) -> Result<(), String> {
    let (supabase_url, supabase_anon_key) = crate::sync::get_supabase_config()?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Client HTTP : {}", e))?;
    let auth_user = crate::auth_guard::verify_supabase_user_token(
        &supabase_url,
        &supabase_anon_key,
        token,
        &client,
    )
    .await?;
    if auth_user.id != user_id {
        return Err(
            "Le jeton de synchronisation ne correspond pas à la session active.".to_string(),
        );
    }
    crate::sync::set_sync_access_token(Some(token.to_string()));
    Ok(())
}

#[tauri::command]
pub async fn trigger_sync(
    app: tauri::AppHandle,
    access_token: Option<String>,
    state: State<'_, DbState>,
) -> Result<SyncStatus, String> {
    let user_id = {
        let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
        crate::auth_guard::require_authenticated(&conn)?.user_id
    };
    if let Some(token) = access_token.as_ref().filter(|t| !t.trim().is_empty()) {
        accept_sync_token_for_session(&user_id, token).await?;
    }

    let db_path = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Impossible de trouver le dossier de données : {}", e))?
        .join("orion.sqlite");

    crate::sync::run_manual_sync(db_path).await
}

/// Enregistre le JWT utilisateur pour la synchronisation (jamais une clé service_role).
#[tauri::command]
pub async fn set_sync_access_token(
    token: Option<String>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let (user_id, school_id) = {
        let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
        let user = crate::auth_guard::require_authenticated(&conn)?;
        (user.user_id, user.school_id)
    };
    match token.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => {
            accept_sync_token_for_session(&user_id, t).await?;
            crate::sync::set_sync_school_id(Some(school_id));
        }
        None => {
            crate::sync::set_sync_access_token(None);
            crate::sync::set_sync_school_id(None);
        }
    }
    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : Liste des mutations en attente
// ──────────────────────────────────────────────
#[tauri::command]
pub fn get_pending_mutations(app: tauri::AppHandle) -> Result<Vec<PendingMutation>, String> {
    let db_path = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Impossible de trouver le dossier de données : {}", e))?
        .join("orion.sqlite");

    crate::sync::get_pending_mutations_internal(&db_path)
}

// ──────────────────────────────────────────────
// COMMANDE : Liste des conflits à résoudre
// ──────────────────────────────────────────────
#[tauri::command]
pub fn get_sync_conflicts(app: tauri::AppHandle) -> Result<Vec<InboxConflict>, String> {
    let db_path = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Impossible de trouver le dossier de données : {}", e))?
        .join("orion.sqlite");

    crate::sync::get_conflicts_internal(&db_path)
}

// ──────────────────────────────────────────────
// COMMANDE : Supprimer TOUS les conflits en attente
// ──────────────────────────────────────────────
#[tauri::command]
pub fn purge_all_sync_conflicts(
    app: tauri::AppHandle,
    state: State<'_, DbState>,
) -> Result<usize, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::require_super_admin(&conn)?;
    let db_path = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Impossible de trouver le dossier de données : {}", e))?
        .join("orion.sqlite");

    crate::sync::purge_all_conflicts_internal(&db_path)
}

// ──────────────────────────────────────────────
// COMMANDE : Résolution manuelle d'un conflit
// ──────────────────────────────────────────────
#[tauri::command]
pub fn resolve_sync_conflict(
    inbox_id: String,
    choice: String, // "LOCAL" ou "REMOTE"
    app: tauri::AppHandle,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    let session = crate::auth_guard::require_authenticated(&conn)?;
    crate::auth_guard::authorize(&conn, &session.school_id, &["DIRECTION"])?;
    drop(conn);

    let db_path = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Impossible de trouver le dossier de données : {}", e))?
        .join("orion.sqlite");

    crate::sync::resolve_conflict_internal(&db_path, &inbox_id, &choice)
}

// ──────────────────────────────────────────────
// COMMANDE : Enregistrer les paramètres de l'établissement (Offline-First)
// ──────────────────────────────────────────────
#[tauri::command]
pub fn save_school_settings(
    payload: String,
    school_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données")?;

    let s: serde_json::Value = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
    let get = |key: &str| s.get(key).and_then(|v| v.as_str());

    // Établissement courant : l'identifiant transmis par le front (école de
    // l'utilisateur connecté) est prioritaire ; à défaut, première école locale.
    let school_id: String = school_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            conn.query_row(
                "SELECT id FROM schools ORDER BY (id = 'school-1') ASC, created_at ASC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| "school-1".to_string())
        });

    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SUPER_ADMIN"])?;

    // Garantir l'existence de la ligne (la colonne name est NOT NULL).
    conn.execute(
        "INSERT INTO schools (id, name) VALUES (?1, ?2) ON CONFLICT(id) DO NOTHING",
        rusqlite::params![school_id, get("name").unwrap_or("")],
    )
    .map_err(|e| format!("Erreur SQLite INSERT schools: {}", e))?;

    conn.execute(
        "UPDATE schools SET 
            name = ?1, short_name = ?2, address = ?3, city = ?4, country = ?5, 
            phone_primary = ?6, phone_secondary = ?7, email = ?8, website = ?9, 
            currency = ?10, timezone = ?11,
            logo_url = ?12, stamp_url = ?13, signature_url = ?14,
            ministry_name = ?15, head_title = ?16, head_name = ?17,
            slogan = ?18, registration_number = ?19,
            updated_at = CURRENT_TIMESTAMP
         WHERE id = ?20",
        rusqlite::params![
            get("name").unwrap_or(""),
            get("short_name"),
            get("address"),
            get("city"),
            get("country"),
            get("phone"),
            get("phone_secondary"),
            get("email"),
            get("website"),
            get("currency"),
            get("timezone"),
            get("logo_url"),
            get("stamp_url"),
            get("signature_url"),
            get("ministry_name"),
            get("head_title"),
            get("head_name"),
            get("slogan"),
            get("registration_number"),
            school_id
        ],
    )
    .map_err(|e| format!("Erreur SQLite UPDATE schools: {}", e))?;

    // Synchronise les paramètres et l'identité visuelle (logo, cachet, signature...)
    // vers Supabase via l'outbox. On utilise UPDATE (PATCH ?id=eq.<id>) car la
    // création/suppression d'école reste réservée au SUPER_ADMIN côté RLS.
    if school_id != "school-1" {
        if let Ok(sync_payload) = remote_payload(&conn, "schools", &school_id) {
            let _ = record_mutation(&conn, &school_id, "schools", &school_id, "UPDATE", &sync_payload);
        }
    }

    conn.execute(
        "INSERT INTO audit_logs (id, school_id, action, entity_type, new_data) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![uuid::Uuid::new_v4().to_string(), school_id, "UPDATE_SETTINGS", "schools", &payload]
    ).unwrap_or(0);

    Ok(())
}

#[tauri::command(async)]
pub fn get_school_settings(
    school_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<serde_json::Value, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données")?;

    // Établissement courant : l'identifiant transmis par le front (école de
    // l'utilisateur connecté) est prioritaire ; à défaut, on retombe sur la
    // première école locale connue (compatibilité mono-établissement), afin de
    // refléter le nom réel créé par le super-administrateur.
    let school_id: String = school_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            conn.query_row(
                "SELECT id FROM schools ORDER BY (id = 'school-1') ASC, created_at ASC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| "school-1".to_string())
        });

    let mut stmt = conn.prepare(
        "SELECT name, short_name, address, city, country, phone_primary, phone_secondary, email, website, currency, timezone,
                logo_url, stamp_url, signature_url, ministry_name, head_title, head_name, slogan, registration_number
         FROM schools WHERE id = ?1"
    ).map_err(|e| e.to_string())?;

    let settings = stmt.query_row(rusqlite::params![school_id], |row| {
        let g = |i: usize| -> rusqlite::Result<String> {
            Ok(row.get::<_, Option<String>>(i)?.unwrap_or_default())
        };
        Ok(serde_json::json!({
            "name": g(0)?,
            "short_name": g(1)?,
            "address": g(2)?,
            "city": g(3)?,
            "country": g(4)?,
            "phone": g(5)?,
            "phone_secondary": g(6)?,
            "email": g(7)?,
            "website": g(8)?,
            "currency": g(9)?,
            "timezone": g(10)?,
            "logo_url": g(11)?,
            "stamp_url": g(12)?,
            "signature_url": g(13)?,
            "ministry_name": g(14)?,
            "head_title": g(15)?,
            "head_name": g(16)?,
            "slogan": g(17)?,
            "registration_number": g(18)?,
        }))
    });

    match settings {
        Ok(s) => Ok(s),
        // Aucune ligne encore enregistrée : renvoyer un objet vide plutôt qu'une erreur,
        // pour que le formulaire des paramètres reste utilisable.
        Err(_) => Ok(serde_json::json!({
            "name": "", "short_name": "", "address": "", "city": "", "country": "",
            "phone": "", "phone_secondary": "", "email": "", "website": "",
            "currency": "", "timezone": "", "logo_url": "", "stamp_url": "", "signature_url": "",
            "ministry_name": "", "head_title": "", "head_name": "", "slogan": "", "registration_number": ""
        })),
    }
}

// ──────────────────────────────────────────────
// COMMANDE : Récupérer les années académiques
// ──────────────────────────────────────────────
#[tauri::command]
pub fn get_academic_years(
    school_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<AcademicYear>, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
    )?;

    let mut stmt = conn.prepare("SELECT id, school_id, name, start_date, end_date, status, is_current FROM academic_years WHERE school_id = ?1 ORDER BY start_date DESC").map_err(|e| e.to_string())?;
    let year_iter = stmt
        .query_map(rusqlite::params![school_id], |row| {
            Ok(AcademicYear {
                id: row.get(0)?,
                school_id: row.get(1)?,
                name: row.get(2)?,
                start_date: row.get(3)?,
                end_date: row.get(4)?,
                status: row.get(5)?,
                is_current: row.get::<_, i32>(6)? == 1,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut years = Vec::new();
    for year in year_iter {
        years.push(year.map_err(|e| e.to_string())?);
    }

    Ok(years)
}

// ──────────────────────────────────────────────
// COMMANDE : Créer une année académique
// ──────────────────────────────────────────────
#[tauri::command]
pub fn create_academic_year(
    school_id: String,
    name: String,
    start_date: String,
    end_date: String,
    user_id: String,
    state: State<'_, DbState>,
) -> Result<AcademicYear, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;

    // Check if PLANNED exists
    let planned_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM academic_years WHERE school_id = ?1 AND status = 'PLANNED'",
            rusqlite::params![school_id],
            |row| row.get(0),
        )
        .unwrap_or(0);

    if planned_count > 0 {
        return Err("Une année PLANNED existe déjà pour cet établissement.".to_string());
    }

    let id = uuid::Uuid::new_v4().to_string();

    conn.execute(
        "INSERT INTO academic_years (id, school_id, name, start_date, end_date, status, is_current, created_by)
         VALUES (?1, ?2, ?3, ?4, ?5, 'PLANNED', 0, ?6)",
        rusqlite::params![id, school_id, name, start_date, end_date, user_id],
    ).map_err(|e| e.to_string())?;

    // L'année scolaire est la racine de dépendances des classes, élèves et
    // inscriptions : sans elle dans l'outbox, aucun envoi enfant ne peut aboutir
    // (violation de clé étrangère côté Supabase).
    enqueue_entity(&conn, "academic_years", &school_id, &id);

    Ok(AcademicYear {
        id,
        school_id,
        name,
        start_date: Some(start_date),
        end_date: Some(end_date),
        status: "PLANNED".to_string(),
        is_current: false,
    })
}

// ──────────────────────────────────────────────
// COMMANDE : Modifier une année académique
// ──────────────────────────────────────────────
#[tauri::command]
pub fn update_academic_year(
    id: String,
    school_id: String,
    name: String,
    start_date: String,
    end_date: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;

    conn.execute(
        "UPDATE academic_years SET name = ?1, start_date = ?2, end_date = ?3, updated_at = CURRENT_TIMESTAMP WHERE id = ?4 AND school_id = ?5",
        rusqlite::params![name, start_date, end_date, id, school_id],
    ).map_err(|e| e.to_string())?;

    enqueue_entity(&conn, "academic_years", &school_id, &id);

    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : Ouvrir une année académique (ACTIVE)
// ──────────────────────────────────────────────
#[tauri::command]
pub fn open_academic_year(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;

    // Check if ACTIVE exists
    let active_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM academic_years WHERE school_id = ?1 AND status = 'ACTIVE'",
            rusqlite::params![school_id],
            |row| row.get(0),
        )
        .unwrap_or(0);

    if active_count > 0 {
        return Err("Une année ACTIVE existe déjà. Veuillez la clôturer d'abord.".to_string());
    }

    conn.execute(
        "UPDATE academic_years SET status = 'ACTIVE', is_current = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?1 AND school_id = ?2",
        rusqlite::params![id, school_id],
    ).map_err(|e| e.to_string())?;

    enqueue_entity(&conn, "academic_years", &school_id, &id);

    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : Clôturer une année académique
// ──────────────────────────────────────────────
#[tauri::command]
pub fn close_academic_year(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;

    let status: String = conn
        .query_row(
            "SELECT status FROM academic_years WHERE id = ?1 AND school_id = ?2",
            rusqlite::params![id, school_id],
            |row| row.get(0),
        )
        .map_err(|_| "Année introuvable.".to_string())?;

    if status != "ACTIVE" {
        return Err("Seule une année ACTIVE peut être clôturée.".to_string());
    }

    conn.execute(
        "UPDATE academic_years SET status = 'CLOSED', is_current = 0, closed_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP WHERE id = ?1 AND school_id = ?2",
        rusqlite::params![id, school_id],
    ).map_err(|e| e.to_string())?;

    enqueue_entity(&conn, "academic_years", &school_id, &id);

    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : Archiver une année académique
// ──────────────────────────────────────────────
#[tauri::command]
pub fn archive_academic_year(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;

    let status: String = conn
        .query_row(
            "SELECT status FROM academic_years WHERE id = ?1 AND school_id = ?2",
            rusqlite::params![id, school_id],
            |row| row.get(0),
        )
        .map_err(|_| "Année introuvable.".to_string())?;

    if status != "CLOSED" {
        return Err(
            "Seule une année CLOSED peut être archivée. Clôturez l'année d'abord.".to_string(),
        );
    }

    conn.execute(
        "UPDATE academic_years SET status = 'ARCHIVED', updated_at = CURRENT_TIMESTAMP WHERE id = ?1 AND school_id = ?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;

    enqueue_entity(&conn, "academic_years", &school_id, &id);

    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : Supprimer une année académique
// ──────────────────────────────────────────────
#[tauri::command]
pub fn delete_academic_year(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;

    // On refuse de supprimer l'année active
    let status: String = conn
        .query_row(
            "SELECT status FROM academic_years WHERE id = ?1 AND school_id = ?2",
            rusqlite::params![id, school_id],
            |row| row.get(0),
        )
        .map_err(|_| "Année introuvable.".to_string())?;

    if status == "ACTIVE" {
        return Err(
            "Impossible de supprimer l'année active. Veuillez d'abord la clôturer.".to_string(),
        );
    }

    // Collecter les IDs des entités enfants AVANT de les supprimer,
    // pour pouvoir enregistrer des mutations DELETE pour chaque.
    let enrollment_ids: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT id FROM enrollments WHERE academic_year_id = ?1")
            .map_err(|e| e.to_string())?;
        let result = stmt
            .query_map(rusqlite::params![id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        result
    };
    let class_ids: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT id FROM classes WHERE academic_year_id = ?1")
            .map_err(|e| e.to_string())?;
        let result = stmt
            .query_map(rusqlite::params![id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        result
    };

    let tx = conn.transaction().map_err(|e| e.to_string())?;

    // Suppression en cascade des données liées (ordre des dépendances)
    tx.execute(
        "DELETE FROM enrollment_history WHERE academic_year_id = ?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;

    tx.execute(
        "DELETE FROM enrollments WHERE academic_year_id = ?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;

    tx.execute(
        "DELETE FROM classes WHERE academic_year_id = ?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;

    tx.execute(
        "DELETE FROM academic_years WHERE id = ?1 AND school_id = ?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;

    // Enregistrer les mutations DELETE pour la sync (enfants d'abord, puis parent)
    for eid in &enrollment_ids {
        let payload = serde_json::json!({ "id": eid });
        let mid = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES (?1, ?2, 'enrollments', ?3, 'DELETE', ?4, 'PENDING')",
            rusqlite::params![mid, school_id, eid, payload.to_string()],
        ).map_err(|e| e.to_string())?;
    }
    for cid in &class_ids {
        let payload = serde_json::json!({ "id": cid });
        let mid = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES (?1, ?2, 'classes', ?3, 'DELETE', ?4, 'PENDING')",
            rusqlite::params![mid, school_id, cid, payload.to_string()],
        ).map_err(|e| e.to_string())?;
    }
    let payload = serde_json::json!({ "id": id });
    let mid = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES (?1, ?2, 'academic_years', ?3, 'DELETE', ?4, 'PENDING')",
        rusqlite::params![mid, school_id, id, payload.to_string()],
    ).map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())?;

    Ok(())
}

fn write_transfer_audit(
    conn: &Connection,
    school_id: &str,
    user_id: Option<&str>,
    action: &str,
    enrollment_id: &str,
    old_class_id: Option<&str>,
    new_class_id: Option<&str>,
    reason: Option<&str>,
) -> Result<(), String> {
    let old_data = serde_json::json!({ "class_id": old_class_id });
    let mut new_data = serde_json::json!({ "class_id": new_class_id });
    if let Some(reason) = reason {
        new_data["reason"] = serde_json::Value::String(reason.to_string());
    }

    conn.execute(
        "INSERT INTO audit_logs (id, school_id, user_id, action, entity_type, entity_id, old_data, new_data)
         VALUES (?1, ?2, ?3, ?4, 'enrollments', ?5, ?6, ?7)",
        rusqlite::params![
            uuid::Uuid::new_v4().to_string(),
            school_id,
            user_id,
            action,
            enrollment_id,
            old_data.to_string(),
            new_data.to_string()
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

fn deny_transfer(
    conn: &Connection,
    school_id: &str,
    user_id: Option<&str>,
    enrollment_id: &str,
    old_class_id: Option<&str>,
    new_class_id: Option<&str>,
    reason: &str,
) -> String {
    let _ = write_transfer_audit(
        conn,
        school_id,
        user_id,
        "TRANSFER_CLASS_DENIED",
        enrollment_id,
        old_class_id,
        new_class_id,
        Some(reason),
    );
    reason.to_string()
}

// ──────────────────────────────────────────────
// COMMANDE : Transfert de classe (même année scolaire)
// Distincte de la promotion : on reste dans la même année,
// on change seulement la classe de l'inscription.
// ──────────────────────────────────────────────
#[tauri::command]
pub fn transfer_class_within_year(
    enrollment_id: String,
    new_class_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    transfer_class_within_year_conn(&mut conn, &enrollment_id, new_class_id.as_deref())
}

pub(crate) fn transfer_class_within_year_conn(
    conn: &mut Connection,
    enrollment_id: &str,
    new_class_id: Option<&str>,
) -> Result<(), String> {
    let (school_id, academic_year_id, old_class_id): (String, String, Option<String>) = conn
        .query_row(
            "SELECT school_id, academic_year_id, class_id FROM enrollments WHERE id = ?1",
            rusqlite::params![enrollment_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|_| "Inscription introuvable.".to_string())?;

    let session = match crate::auth_guard::require_authenticated(conn) {
        Ok(session) => session,
        Err(err) => {
            return Err(deny_transfer(
                conn,
                &school_id,
                None,
                enrollment_id,
                old_class_id.as_deref(),
                new_class_id,
                &err,
            ));
        }
    };

    if session.school_id != school_id {
        let err = format!(
            "Accès refusé : vous n'avez pas autorité sur l'établissement '{}'.",
            school_id
        );
        return Err(deny_transfer(
            conn,
            &school_id,
            Some(&session.user_id),
            enrollment_id,
            old_class_id.as_deref(),
            new_class_id,
            &err,
        ));
    }

    let has_pedagogical_role: bool = conn.query_row(
        "SELECT EXISTS(
            SELECT 1
            FROM user_roles ur
            JOIN roles r ON ur.role_id = r.id
            JOIN profiles p ON p.user_id = ur.user_id AND p.school_id = ur.school_id AND p.deleted_at IS NULL
            WHERE ur.user_id = ?1
              AND ur.school_id = ?2
              AND r.name IN ('DIRECTION', 'SECRETAIRE')
         )",
        rusqlite::params![session.user_id, school_id],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())?;

    if !has_pedagogical_role {
        let err = "Action refusée : rôle(s) requis — DIRECTION, SECRETAIRE.".to_string();
        return Err(deny_transfer(
            conn,
            &school_id,
            Some(&session.user_id),
            enrollment_id,
            old_class_id.as_deref(),
            new_class_id,
            &err,
        ));
    }

    if let Err(err) = crate::auth_guard::require_active_license_for_session(conn, &session) {
        return Err(deny_transfer(
            conn,
            &school_id,
            Some(&session.user_id),
            enrollment_id,
            old_class_id.as_deref(),
            new_class_id,
            &err,
        ));
    }

    if let Err(err) = ensure_year_is_open(conn, &school_id, &academic_year_id) {
        return Err(deny_transfer(
            conn,
            &school_id,
            Some(&session.user_id),
            enrollment_id,
            old_class_id.as_deref(),
            new_class_id,
            &err,
        ));
    }

    if let Some(cid) = new_class_id {
        let class_year: String = match conn.query_row(
            "SELECT academic_year_id FROM classes WHERE id = ?1 AND school_id = ?2",
            rusqlite::params![cid, school_id],
            |row| row.get(0),
        ) {
            Ok(year) => year,
            Err(_) => {
                let err = "Classe introuvable ou n'appartient pas à cet établissement.".to_string();
                return Err(deny_transfer(
                    conn,
                    &school_id,
                    Some(&session.user_id),
                    enrollment_id,
                    old_class_id.as_deref(),
                    new_class_id,
                    &err,
                ));
            }
        };

        if class_year != academic_year_id {
            let err = "La classe cible n'appartient pas à la même année scolaire. Utilisez la promotion pour changer d'année.".to_string();
            return Err(deny_transfer(
                conn,
                &school_id,
                Some(&session.user_id),
                enrollment_id,
                old_class_id.as_deref(),
                new_class_id,
                &err,
            ));
        }
    }

    let tx = conn.transaction().map_err(|e| e.to_string())?;

    tx.execute(
        "UPDATE enrollments SET class_id = ?1, enrollment_type = 'TRANSFER_CLASS', previous_class_id = ?2 WHERE id = ?3",
        rusqlite::params![new_class_id, old_class_id, enrollment_id],
    )
    .map_err(|e| e.to_string())?;

    let history_id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO enrollment_history (id, enrollment_id, student_id, academic_year_id, from_class_id, to_class_id, reason, changed_by)
         SELECT ?1, ?2, student_id, ?3, ?4, ?5, ?6, ?7 FROM enrollments WHERE id = ?2",
        rusqlite::params![
            history_id,
            enrollment_id,
            academic_year_id,
            old_class_id,
            new_class_id,
            format!("TRANSFER_CLASS: {:?} → {:?}", old_class_id, new_class_id),
            session.user_id
        ],
    )
    .map_err(|e| e.to_string())?;

    write_transfer_audit(
        &tx,
        &school_id,
        Some(&session.user_id),
        "TRANSFER_CLASS",
        enrollment_id,
        old_class_id.as_deref(),
        new_class_id,
        None,
    )?;

    enqueue_entity(&tx, "enrollments", &school_id, enrollment_id);
    tx.commit().map_err(|e| e.to_string())?;

    Ok(())
}

struct SyncLocalUserInput<'a> {
    token: Option<&'a str>,
    user_id: &'a str,
    school_id: &'a str,
    school_name: &'a str,
    first_name: Option<&'a str>,
    last_name: Option<&'a str>,
    staff_id: Option<&'a str>,
    role_name: Option<&'a str>,
    short_name: Option<&'a str>,
    address: Option<&'a str>,
    city: Option<&'a str>,
    country: Option<&'a str>,
    phone_primary: Option<&'a str>,
    phone_secondary: Option<&'a str>,
    school_email: Option<&'a str>,
    website: Option<&'a str>,
    currency: Option<&'a str>,
    timezone: Option<&'a str>,
    logo_url: Option<&'a str>,
}

fn clean_sync_optional(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

fn sync_local_user_conn(
    conn: &mut rusqlite::Connection,
    input: &SyncLocalUserInput<'_>,
) -> Result<(), String> {
    let token = clean_sync_optional(input.token).ok_or_else(|| {
        "Synchronisation locale refusée : jeton cloud vérifié absent.".to_string()
    })?;
    let verified_token = crate::sync::current_sync_access_token().ok_or_else(|| {
        "Synchronisation locale refusée : jeton cloud vérifié absent.".to_string()
    })?;
    if verified_token.as_str() != token {
        return Err("Synchronisation locale refusée : le jeton fourni n'est pas une session cloud vérifiée.".to_string());
    }

    let session = crate::auth_guard::require_authenticated(conn)?;
    let _ = input.role_name;

    let provided_user_id = input.user_id.trim();
    if !provided_user_id.is_empty() && provided_user_id != session.user_id {
        return Err("Usurpation d'identité détectée : l'identifiant utilisateur ne correspond pas à la session vérifiée.".to_string());
    }

    let provided_school_id = input.school_id.trim();
    if !session.is_super_admin
        && !provided_school_id.is_empty()
        && provided_school_id != session.school_id
    {
        return Err(
            "Accès refusé : l'établissement fourni ne correspond pas à la session vérifiée."
                .to_string(),
        );
    }

    let effective_email = session
        .email
        .clone()
        .unwrap_or_else(|| format!("{}@orion.app", session.user_id));
    let effective_school_id = if session.is_super_admin {
        let trimmed = session.school_id.trim();
        if trimmed == "school-main" {
            String::new()
        } else {
            trimmed.to_string()
        }
    } else {
        session.school_id.clone()
    };
    let effective_user_id = session.user_id.clone();

    let has_school_role = !session.is_super_admin
        || session
            .roles
            .iter()
            .any(|r| !r.eq_ignore_ascii_case("SUPER_ADMIN"));
    let profile_school_id: Option<&str> = if has_school_role && !effective_school_id.is_empty() {
        Some(effective_school_id.as_str())
    } else {
        None
    };

    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Impossible de démarrer la transaction SQLite : {}", e))?;

    if !effective_school_id.is_empty() {
        tx.execute(
            "INSERT INTO schools (id, name, short_name, address, city, country, phone_primary, phone_secondary, email, website, currency, timezone, logo_url)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
                name = CASE
                         WHEN TRIM(COALESCE(excluded.name, '')) <> ''
                              AND excluded.name NOT IN ('École', 'Établissement', 'Établissement Principal')
                         THEN excluded.name
                         ELSE schools.name END,
                short_name      = COALESCE(NULLIF(TRIM(COALESCE(excluded.short_name, '')), ''), schools.short_name),
                address         = COALESCE(NULLIF(TRIM(COALESCE(excluded.address, '')), ''), schools.address),
                city            = COALESCE(NULLIF(TRIM(COALESCE(excluded.city, '')), ''), schools.city),
                country         = COALESCE(NULLIF(TRIM(COALESCE(excluded.country, '')), ''), schools.country),
                phone_primary   = COALESCE(NULLIF(TRIM(COALESCE(excluded.phone_primary, '')), ''), schools.phone_primary),
                phone_secondary = COALESCE(NULLIF(TRIM(COALESCE(excluded.phone_secondary, '')), ''), schools.phone_secondary),
                email           = COALESCE(NULLIF(TRIM(COALESCE(excluded.email, '')), ''), schools.email),
                website         = COALESCE(NULLIF(TRIM(COALESCE(excluded.website, '')), ''), schools.website),
                currency        = COALESCE(NULLIF(TRIM(COALESCE(excluded.currency, '')), ''), schools.currency),
                timezone        = COALESCE(NULLIF(TRIM(COALESCE(excluded.timezone, '')), ''), schools.timezone),
                logo_url        = COALESCE(NULLIF(TRIM(COALESCE(excluded.logo_url, '')), ''), schools.logo_url)",
            rusqlite::params![
                effective_school_id, input.school_name, input.short_name, input.address, input.city,
                input.country, input.phone_primary, input.phone_secondary, input.school_email,
                input.website, input.currency, input.timezone, input.logo_url
            ],
        ).map_err(|e| format!("Erreur sync école: {}", e))?;
    }

    let _ = tx.execute(
        "UPDATE users SET email = email || '.relinked.' || substr(id, 1, 8), username = NULL
         WHERE LOWER(email) = LOWER(?1) AND id != ?2 AND status = 'ACTIVE'",
        rusqlite::params![effective_email, effective_user_id],
    );
    let _ = tx.execute(
        "UPDATE users SET username = NULL WHERE LOWER(username) = LOWER(?1) AND id != ?2",
        rusqlite::params![effective_email, effective_user_id],
    );

    tx.execute(
        "INSERT INTO users (id, email, username, status) VALUES (?1, ?2, ?2, 'ACTIVE')
         ON CONFLICT(id) DO UPDATE SET email = excluded.email,
             username = COALESCE(users.username, excluded.username)",
        rusqlite::params![effective_user_id, effective_email],
    )
    .map_err(|e| format!("Erreur sync utilisateur: {}", e))?;

    let existing_profile: Option<String> = tx
        .query_row(
            "SELECT id FROM profiles
          WHERE user_id = ?1
          ORDER BY (school_id IS ?2) DESC, (deleted_at IS NULL) DESC
          LIMIT 1",
            rusqlite::params![effective_user_id, profile_school_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("Erreur lecture profil: {}", e))?;

    let is_direction = session
        .roles
        .iter()
        .any(|role| role.eq_ignore_ascii_case("DIRECTION"));

    let requested_staff_id = clean_sync_optional(input.staff_id);
    let requested_staff_valid = if let Some(school_for_staff) = profile_school_id {
        match requested_staff_id {
            Some(staff_id) => {
                tx.query_row(
                    "SELECT COUNT(*) FROM staff WHERE id = ?1 AND school_id = ?2",
                    rusqlite::params![staff_id, school_for_staff],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap_or(0)
                    > 0
            }
            None => false,
        }
    } else {
        false
    };

    let resolved_staff_id = if requested_staff_valid {
        requested_staff_id.map(str::to_string)
    } else if let Some(school_for_staff) = profile_school_id {
        let by_email: Option<String> = tx
            .query_row(
                "SELECT id FROM staff
              WHERE school_id = ?1 AND email IS NOT NULL
                AND lower(email) = lower(?2)
              LIMIT 1",
                rusqlite::params![school_for_staff, effective_email],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("Erreur recherche personnel: {}", e))?;

        if by_email.is_some() || !is_direction {
            by_email
        } else {
            tx.query_row(
                "SELECT id FROM staff
                  WHERE school_id = ?1 AND matricule LIKE '%-P-0001'
                  ORDER BY matricule
                  LIMIT 1",
                rusqlite::params![school_for_staff],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("Erreur recherche responsable: {}", e))?
        }
    } else {
        None
    };

    let (default_first, default_last) = if session.is_super_admin && !is_direction {
        ("Super", "Admin")
    } else {
        ("Direction", "Établissement")
    };
    let f_name = clean_sync_optional(input.first_name)
        .unwrap_or(default_first)
        .to_string();
    let l_name = clean_sync_optional(input.last_name)
        .unwrap_or(default_last)
        .to_string();

    match existing_profile {
        Some(profile_id) => {
            tx.execute(
                "UPDATE profiles
                    SET school_id  = ?1,
                        first_name = COALESCE(?2, first_name),
                        last_name  = COALESCE(?3, last_name),
                        staff_id   = COALESCE(?4, staff_id),
                        deleted_at = NULL,
                        updated_at = CURRENT_TIMESTAMP
                  WHERE id = ?5",
                rusqlite::params![
                    profile_school_id,
                    f_name,
                    l_name,
                    resolved_staff_id,
                    profile_id
                ],
            )
            .map_err(|e| format!("Erreur sync profil: {}", e))?;
        }
        None => {
            let profile_id = format!("prof-{}", effective_user_id);
            tx.execute(
                "INSERT INTO profiles (id, user_id, school_id, first_name, last_name, staff_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
                 ON CONFLICT(id) DO UPDATE SET
                    school_id  = excluded.school_id,
                    first_name = excluded.first_name,
                    last_name  = excluded.last_name,
                    staff_id   = excluded.staff_id,
                    deleted_at = NULL,
                    updated_at = CURRENT_TIMESTAMP",
                rusqlite::params![profile_id, effective_user_id, profile_school_id, f_name, l_name, resolved_staff_id],
            ).map_err(|e| format!("Erreur création profil: {}", e))?;
        }
    }

    tx.commit()
        .map_err(|e| format!("Erreur validation synchronisation locale : {}", e))?;
    Ok(())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn sync_local_user(
    token: Option<String>,
    user_id: String,
    email: String,
    school_id: String,
    school_name: String,
    first_name: Option<String>,
    last_name: Option<String>,
    staff_id: Option<String>,
    role_name: Option<String>,
    short_name: Option<String>,
    address: Option<String>,
    city: Option<String>,
    country: Option<String>,
    phone_primary: Option<String>,
    phone_secondary: Option<String>,
    school_email: Option<String>,
    website: Option<String>,
    currency: Option<String>,
    timezone: Option<String>,
    logo_url: Option<String>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    let _ = email;

    let input = SyncLocalUserInput {
        token: token.as_deref(),
        user_id: &user_id,
        school_id: &school_id,
        school_name: &school_name,
        first_name: first_name.as_deref(),
        last_name: last_name.as_deref(),
        staff_id: staff_id.as_deref(),
        role_name: role_name.as_deref(),
        short_name: short_name.as_deref(),
        address: address.as_deref(),
        city: city.as_deref(),
        country: country.as_deref(),
        phone_primary: phone_primary.as_deref(),
        phone_secondary: phone_secondary.as_deref(),
        school_email: school_email.as_deref(),
        website: website.as_deref(),
        currency: currency.as_deref(),
        timezone: timezone.as_deref(),
        logo_url: logo_url.as_deref(),
    };

    sync_local_user_conn(&mut conn, &input)
}

// ──────────────────────────────────────────────
// COMMANDE : Classes
// ──────────────────────────────────────────────
use crate::models::{Class, StudentEnrollment};

fn ensure_year_is_open(
    conn: &rusqlite::Connection,
    school_id: &str,
    year_id: &str,
) -> Result<(), String> {
    let status: String = conn
        .query_row(
            "SELECT status FROM academic_years WHERE id = ?1 AND school_id = ?2",
            rusqlite::params![year_id, school_id],
            |row| row.get(0),
        )
        .map_err(|_| "Année introuvable.".to_string())?;

    if status == "CLOSED" || status == "ARCHIVED" {
        return Err(
            "L'année sélectionnée est clôturée ou archivée. Modification impossible.".to_string(),
        );
    }
    Ok(())
}

// `async` : exécuté sur un thread séparé pour ne jamais bloquer l'interface.
#[tauri::command(async)]
pub fn get_classes(
    school_id: String,
    academic_year_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<Class>, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
    )?;
    let mut stmt = conn
        .prepare(
            "
        SELECT c.id, c.school_id, c.academic_year_id, c.name, c.level,
               (SELECT COUNT(*) FROM enrollments e
                 WHERE e.class_id = c.id
                   AND e.academic_year_id = c.academic_year_id
                   AND e.status = 'ACTIVE') AS student_count,
               c.level_id, c.series_id,
               c.homeroom_teacher_id,
               (st.prenoms || ' ' || st.nom) AS homeroom_teacher_name
        FROM classes c
        LEFT JOIN staff st ON c.homeroom_teacher_id = st.id
        WHERE c.school_id = ?1 AND c.academic_year_id = ?2
        ORDER BY c.name ASC
    ",
        )
        .map_err(|e| e.to_string())?;
    let classes_iter = stmt
        .query_map(rusqlite::params![school_id, academic_year_id], |row| {
            Ok(Class {
                id: row.get(0)?,
                school_id: row.get(1)?,
                academic_year_id: row.get(2)?,
                name: row.get(3)?,
                level: row.get(4)?,
                student_count: row.get(5)?,
                level_id: row.get(6)?,
                series_id: row.get(7)?,
                homeroom_teacher_id: row.get(8)?,
                homeroom_teacher_name: row.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut classes = Vec::new();
    for class in classes_iter {
        classes.push(class.map_err(|e| e.to_string())?);
    }

    Ok(classes)
}

#[tauri::command]
pub fn create_class(
    school_id: String,
    academic_year_id: String,
    name: String,
    level: Option<String>,
    level_id: Option<String>,
    series_id: Option<String>,
    homeroom_teacher_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<Class, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;
    let id = uuid::Uuid::new_v4().to_string();

    conn.execute(
        "INSERT INTO classes (id, school_id, academic_year_id, name, level, level_id, series_id, homeroom_teacher_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![id, school_id, academic_year_id, name, level, level_id, series_id, homeroom_teacher_id],
    ).map_err(|e| e.to_string())?;

    enqueue_entity(&conn, "classes", &school_id, &id);

    Ok(Class {
        id,
        school_id,
        academic_year_id,
        name,
        level,
        student_count: 0,
        level_id,
        series_id,
        homeroom_teacher_id,
        homeroom_teacher_name: None,
    })
}

#[tauri::command]
pub fn update_class(
    id: String,
    name: String,
    level: Option<String>,
    level_id: Option<String>,
    series_id: Option<String>,
    homeroom_teacher_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;

    let (school_id, academic_year_id): (String, String) = conn
        .query_row(
            "SELECT school_id, academic_year_id FROM classes WHERE id = ?1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| "Classe introuvable".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;

    conn.execute(
        "UPDATE classes SET name = ?1, level = ?2, level_id = ?3, series_id = ?4, homeroom_teacher_id = ?5 WHERE id = ?6",
        rusqlite::params![name, level, level_id, series_id, homeroom_teacher_id, id],
    ).map_err(|e| e.to_string())?;

    enqueue_entity(&conn, "classes", &school_id, &id);
    Ok(())
}

#[tauri::command]
pub fn delete_class(id: String, state: State<'_, DbState>) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;

    let (school_id, academic_year_id): (String, String) = conn
        .query_row(
            "SELECT school_id, academic_year_id FROM classes WHERE id = ?1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| "Classe introuvable".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;

    // Les élèves de la classe passent en "non assigné" au lieu d'être supprimés
    conn.execute(
        "UPDATE enrollments SET class_id = NULL WHERE class_id = ?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;

    conn.execute("DELETE FROM classes WHERE id = ?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;

    // Enregistrer la mutation DELETE pour la sync Supabase
    let payload = serde_json::json!({ "id": id });
    let mutation_id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES (?1, ?2, 'classes', ?3, 'DELETE', ?4, 'PENDING')",
        rusqlite::params![mutation_id, school_id, id, payload.to_string()],
    ).map_err(|e| e.to_string())?;

    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : Élèves et Inscriptions
// ──────────────────────────────────────────────
#[tauri::command]
pub fn delete_enrollment(id: String, state: State<'_, DbState>) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    let (school_id, academic_year_id, student_id): (String, String, String) = conn
        .query_row(
            "SELECT school_id, academic_year_id, student_id FROM enrollments WHERE id = ?1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|_| "Inscription introuvable".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;

    // Collecter les IDs d'historique liés avant suppression
    let history_ids: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT id FROM enrollment_history WHERE enrollment_id = ?1")
            .map_err(|e| e.to_string())?;
        let result = stmt
            .query_map(rusqlite::params![id], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        result
    };

    // Supprimer d'abord l'historique lié (clé étrangère enrollment_id → enrollments.id)
    conn.execute(
        "DELETE FROM enrollment_history WHERE enrollment_id = ?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM enrollments WHERE id = ?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;

    // Vérifier si cet étudiant a d'autres inscriptions. Si non, supprimer aussi l'étudiant.
    let other_enrollments: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM enrollments WHERE student_id = ?1",
            rusqlite::params![student_id],
            |row| row.get(0),
        )
        .unwrap_or(0);

    if other_enrollments == 0 {
        conn.execute(
            "DELETE FROM students WHERE id = ?1",
            rusqlite::params![student_id],
        )
        .map_err(|e| e.to_string())?;
        // Mutation DELETE pour l'étudiant
        let payload = serde_json::json!({ "id": student_id });
        let mid = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES (?1, ?2, 'students', ?3, 'DELETE', ?4, 'PENDING')",
            rusqlite::params![mid, school_id, student_id, payload.to_string()],
        ).map_err(|e| e.to_string())?;
    }

    // Mutations DELETE pour l'historique d'inscription
    for hid in &history_ids {
        let payload = serde_json::json!({ "id": hid });
        let mid = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES (?1, ?2, 'enrollment_history', ?3, 'DELETE', ?4, 'PENDING')",
            rusqlite::params![mid, school_id, hid, payload.to_string()],
        ).map_err(|e| e.to_string())?;
    }

    // Mutation DELETE pour l'inscription elle-même
    let payload = serde_json::json!({ "id": id });
    let mutation_id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES (?1, ?2, 'enrollments', ?3, 'DELETE', ?4, 'PENDING')",
        rusqlite::params![mutation_id, school_id, id, payload.to_string()],
    ).map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command(async)]
pub fn get_students(
    school_id: String,
    academic_year_id: String,
    class_id: Option<String>,
    include_photos: Option<bool>,
    state: State<'_, DbState>,
) -> Result<Vec<StudentEnrollment>, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
    )?;

    let photo_field = if include_photos == Some(false) {
        "CAST(NULL AS TEXT) as photo_url"
    } else {
        "s.photo_url"
    };

    let mut query = format!(
        "
        SELECT e.id, e.student_id, e.class_id, e.enrollment_type, e.status,
               s.first_name, s.last_name, s.matricule, {}, c.name as class_name,
               c.level as class_level, s.birth_date, s.birth_place, s.gender, s.address
        FROM enrollments e
        JOIN students s ON e.student_id = s.id
        LEFT JOIN classes c ON e.class_id = c.id
        WHERE e.school_id = ?1 AND e.academic_year_id = ?2
    ",
        photo_field
    );

    if class_id.is_some() {
        query.push_str(" AND e.class_id = ?3");
    }

    query.push_str(" ORDER BY s.last_name ASC, s.first_name ASC");

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;

    let params: Vec<&dyn rusqlite::ToSql> = if let Some(ref cid) = class_id {
        vec![&school_id, &academic_year_id, cid]
    } else {
        vec![&school_id, &academic_year_id]
    };

    let iter = stmt
        .query_map(params.as_slice(), |row| {
            Ok(StudentEnrollment {
                id: row.get(0)?,
                student_id: row.get(1)?,
                class_id: row.get(2)?,
                enrollment_type: row.get(3)?,
                status: row.get(4)?,
                first_name: row.get(5)?,
                last_name: row.get(6)?,
                matricule: row.get(7)?,
                photo_url: row.get(8)?,
                class_name: row.get(9)?,
                class_level: row.get(10)?,
                birth_date: row.get(11)?,
                birth_place: row.get(12)?,
                gender: row.get(13)?,
                address: row.get(14)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut students = Vec::new();
    for student in iter {
        students.push(student.map_err(|e| e.to_string())?);
    }

    Ok(students)
}

#[tauri::command]
pub fn create_student(
    school_id: String,
    academic_year_id: String,
    first_name: String,
    last_name: String,
    class_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<StudentEnrollment, String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;

    let student_id = uuid::Uuid::new_v4().to_string();
    let enrollment_id = uuid::Uuid::new_v4().to_string();
    let matricule = format!(
        "MAT-{}",
        uuid::Uuid::new_v4()
            .simple()
            .to_string()
            .chars()
            .take(8)
            .collect::<String>()
            .to_uppercase()
    );

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO students (id, school_id, first_name, last_name, matricule) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![student_id, school_id, first_name, last_name, matricule],
    ).map_err(|e| e.to_string())?;

    tx.execute(
        "INSERT INTO enrollments (id, school_id, academic_year_id, student_id, class_id, enrollment_type, status)
         VALUES (?1, ?2, ?3, ?4, ?5, 'NEW', 'ACTIVE')",
        rusqlite::params![enrollment_id, school_id, academic_year_id, student_id, class_id],
    ).map_err(|e| e.to_string())?;

    let (class_name, class_level): (Option<String>, Option<String>) = if let Some(ref cid) =
        class_id
    {
        tx.query_row(
            "SELECT name, level FROM classes WHERE id = ?1 AND school_id = ?2 AND academic_year_id = ?3",
            rusqlite::params![cid, school_id, academic_year_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).map_err(|_| "Classe introuvable dans cet établissement.".to_string())?
    } else {
        (None, None)
    };

    let student = serde_json::json!({
        "id": student_id,
        "school_id": school_id,
        "first_name": first_name,
        "last_name": last_name,
        "matricule": matricule
    });

    let enrollment = serde_json::json!({
        "id": enrollment_id,
        "school_id": school_id,
        "academic_year_id": academic_year_id,
        "student_id": student_id,
        "class_id": class_id,
        "enrollment_type": "NEW",
        "status": "ACTIVE"
    });

    record_mutation(&tx, &school_id, "students", &student_id, "INSERT", &student)?;
    record_mutation(
        &tx,
        &school_id,
        "enrollments",
        &enrollment_id,
        "INSERT",
        &enrollment,
    )?;
    tx.commit().map_err(|e| e.to_string())?;

    Ok(StudentEnrollment {
        id: enrollment_id,
        student_id,
        class_id,
        enrollment_type: "NEW".to_string(),
        status: "ACTIVE".to_string(),
        first_name: Some(first_name),
        last_name: Some(last_name),
        matricule: Some(matricule),
        photo_url: None,
        class_name,
        class_level,
        birth_date: None,
        birth_place: None,
        gender: None,
        address: None,
    })
}

#[tauri::command]
pub fn get_student_details(
    student_id: String,
    state: State<'_, DbState>,
) -> Result<crate::models::Student, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;

    // Résoudre le school_id depuis l'élève pour vérifier l'appartenance à l'établissement de la session
    let school_id: String = conn
        .query_row(
            "SELECT school_id FROM students WHERE id = ?1",
            rusqlite::params![student_id],
            |row| row.get(0),
        )
        .map_err(|_| "Élève introuvable.".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
    )?;

    let mut stmt = conn
        .prepare(
            "
        SELECT id, first_name, last_name, birth_date, birth_place, gender, photo_url, matricule,
               address, phone, parent_name, parent_phone, parent_email, blood_type, medical_notes
        FROM students
        WHERE id = ?1
    ",
        )
        .map_err(|e| e.to_string())?;

    let student = stmt
        .query_row(rusqlite::params![student_id], |row| {
            Ok(crate::models::Student {
                id: row.get(0)?,
                first_name: row.get(1)?,
                last_name: row.get(2)?,
                birth_date: row.get(3)?,
                birth_place: row.get(4)?,
                gender: row.get(5)?,
                photo_url: row.get(6)?,
                matricule: row.get(7)?,
                address: row.get(8)?,
                phone: row.get(9)?,
                parent_name: row.get(10)?,
                parent_phone: row.get(11)?,
                parent_email: row.get(12)?,
                blood_type: row.get(13)?,
                medical_notes: row.get(14)?,
            })
        })
        .map_err(|e| e.to_string())?;

    Ok(student)
}

#[tauri::command]
pub fn update_student(
    student: crate::models::Student,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;

    // Résoudre le school_id depuis l'élève pour vérifier l'appartenance
    let school_id: String = conn
        .query_row(
            "SELECT school_id FROM students WHERE id = ?1",
            rusqlite::params![student.id],
            |row| row.get(0),
        )
        .map_err(|_| "Élève introuvable.".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;

    conn.execute(
        "UPDATE students SET
            first_name = ?1, last_name = ?2, birth_date = ?3, birth_place = ?4, gender = ?5,
            photo_url = ?6, matricule = ?7, address = ?8, phone = ?9,
            parent_name = ?10, parent_phone = ?11, parent_email = ?12,
            blood_type = ?13, medical_notes = ?14
         WHERE id = ?15",
        rusqlite::params![
            student.first_name,
            student.last_name,
            student.birth_date,
            student.birth_place,
            student.gender,
            student.photo_url,
            student.matricule,
            student.address,
            student.phone,
            student.parent_name,
            student.parent_phone,
            student.parent_email,
            student.blood_type,
            student.medical_notes,
            student.id
        ],
    )
    .map_err(|e| e.to_string())?;

    // Ajout d'une entrée dans pending_mutations
    let mutation_id = uuid::Uuid::new_v4().to_string();
    let payload = serde_json::to_string(&student).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![mutation_id, school_id, "students", student.id, "UPDATE", payload]
    ).map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn migrate_student(
    school_id: String,
    student_id: String,
    target_academic_year_id: String,
    target_class_id: Option<String>,
    enrollment_type: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    let student_in_school: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM students WHERE id = ?1 AND school_id = ?2",
            rusqlite::params![student_id, school_id],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if student_in_school == 0 {
        return Err("Élève introuvable dans cet établissement.".to_string());
    }
    ensure_year_is_open(&conn, &school_id, &target_academic_year_id)?;

    let exists: bool = conn
        .query_row(
            "SELECT COUNT(*) FROM enrollments WHERE academic_year_id = ?1 AND student_id = ?2",
            rusqlite::params![target_academic_year_id, student_id],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0)
        > 0;

    if exists {
        return Err("Cet élève est déjà inscrit dans l'année cible.".to_string());
    }

    let enrollment_id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    tx.execute(
        "INSERT INTO enrollments (id, school_id, academic_year_id, student_id, class_id, enrollment_type, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'ACTIVE', ?7, ?7)",
        rusqlite::params![enrollment_id, school_id, target_academic_year_id, student_id, target_class_id, enrollment_type, now],
    ).map_err(|e| e.to_string())?;

    let enrollment_payload = serde_json::json!({
        "id": enrollment_id,
        "school_id": school_id,
        "academic_year_id": target_academic_year_id,
        "student_id": student_id,
        "class_id": target_class_id,
        "enrollment_type": enrollment_type,
        "status": "ACTIVE",
        "created_at": now,
        "updated_at": now
    });
    tx.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload)
         VALUES (?1, ?2, 'enrollments', ?3, 'INSERT', ?4)",
        rusqlite::params![uuid::Uuid::new_v4().to_string(), school_id, enrollment_id, enrollment_payload.to_string()],
    )
    .map_err(|e| e.to_string())?;

    let history_id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO enrollment_history (id, enrollment_id, student_id, academic_year_id, reason, changed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            history_id,
            enrollment_id,
            student_id,
            target_academic_year_id,
            enrollment_type,
            now
        ],
    )
    .map_err(|e| e.to_string())?;

    let history_payload = serde_json::json!({
        "id": history_id,
        "enrollment_id": enrollment_id,
        "student_id": student_id,
        "academic_year_id": target_academic_year_id,
        "reason": enrollment_type,
        "changed_at": now
    });
    tx.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload)
         VALUES (?1, ?2, 'enrollment_history', ?3, 'INSERT', ?4)",
        rusqlite::params![uuid::Uuid::new_v4().to_string(), school_id, history_id, history_payload.to_string()],
    )
    .map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())?;

    Ok(())
}

#[derive(Serialize, Deserialize)]
pub struct BulkMigrationItem {
    pub student_id: String,
    pub target_class_id: Option<String>,
    pub enrollment_type: String,
}

#[tauri::command]
pub fn bulk_migrate_students(
    school_id: String,
    target_academic_year_id: String,
    _source_academic_year_id: String,
    students: Vec<BulkMigrationItem>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    ensure_year_is_open(&conn, &school_id, &target_academic_year_id)?;

    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    for item in students {
        let student_in_school: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM students WHERE id = ?1 AND school_id = ?2",
                rusqlite::params![item.student_id, school_id],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if student_in_school == 0 {
            return Err("Élève introuvable dans cet établissement.".to_string());
        }

        let exists: bool = tx
            .query_row(
                "SELECT COUNT(*) FROM enrollments WHERE academic_year_id = ?1 AND student_id = ?2",
                rusqlite::params![target_academic_year_id, item.student_id],
                |row| row.get::<_, i64>(0),
            )
            .unwrap_or(0)
            > 0;

        if exists {
            continue; // Skip already migrated students silently
        }

        let enrollment_id = uuid::Uuid::new_v4().to_string();

        tx.execute(
            "INSERT INTO enrollments (id, school_id, academic_year_id, student_id, class_id, enrollment_type, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'ACTIVE', ?7, ?7)",
            rusqlite::params![enrollment_id, school_id, target_academic_year_id, item.student_id, item.target_class_id, item.enrollment_type, now],
        ).map_err(|e| e.to_string())?;

        let enrollment_payload = serde_json::json!({
            "id": enrollment_id,
            "school_id": school_id,
            "academic_year_id": target_academic_year_id,
            "student_id": item.student_id,
            "class_id": item.target_class_id,
            "enrollment_type": item.enrollment_type,
            "status": "ACTIVE",
            "created_at": now,
            "updated_at": now
        });
        tx.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload)
             VALUES (?1, ?2, 'enrollments', ?3, 'INSERT', ?4)",
            rusqlite::params![uuid::Uuid::new_v4().to_string(), school_id, enrollment_id, enrollment_payload.to_string()],
        ).map_err(|e| e.to_string())?;

        let history_id = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO enrollment_history (id, enrollment_id, student_id, academic_year_id, reason, changed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![history_id, enrollment_id, item.student_id, target_academic_year_id, item.enrollment_type, now]
        ).map_err(|e| e.to_string())?;

        let history_payload = serde_json::json!({
            "id": history_id,
            "enrollment_id": enrollment_id,
            "student_id": item.student_id,
            "academic_year_id": target_academic_year_id,
            "reason": item.enrollment_type,
            "changed_at": now
        });
        tx.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload)
             VALUES (?1, ?2, 'enrollment_history', ?3, 'INSERT', ?4)",
            rusqlite::params![uuid::Uuid::new_v4().to_string(), school_id, history_id, history_payload.to_string()],
        ).map_err(|e| e.to_string())?;
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

// ============================================================
// SESSION 4 : GESTION FINANCIÈRE (Frais scolaires & Paiements)
// ============================================================

#[tauri::command]
pub fn get_fee_structures(
    school_id: String,
    academic_year_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::FeeStructure>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE", "COMPTABLE"])?;
    let mut stmt = conn
        .prepare(
            "SELECT f.id, f.school_id, f.academic_year_id, f.name, f.amount, f.fee_type,
                f.applies_to, f.class_id, f.level, f.due_date, f.is_mandatory,
                c.name as class_name
         FROM fee_structures f
         LEFT JOIN classes c ON f.class_id = c.id
         WHERE f.school_id = ?1 AND f.academic_year_id = ?2
         ORDER BY f.created_at DESC",
        )
        .map_err(|e| e.to_string())?;

    let iter = stmt
        .query_map(rusqlite::params![school_id, academic_year_id], |row| {
            Ok(crate::models::FeeStructure {
                id: row.get(0)?,
                school_id: row.get(1)?,
                academic_year_id: row.get(2)?,
                name: row.get(3)?,
                amount: row.get(4)?,
                fee_type: row.get(5)?,
                applies_to: row.get(6)?,
                class_id: row.get(7)?,
                level: row.get(8)?,
                due_date: row.get(9)?,
                is_mandatory: row.get(10)?,
                class_name: row.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut res = Vec::new();
    for item in iter {
        if let Ok(fs) = item {
            res.push(fs);
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn create_fee_structure(
    school_id: String,
    academic_year_id: String,
    name: String,
    amount: i64,
    fee_type: String,
    applies_to: String,
    class_id: Option<String>,
    level: Option<String>,
    due_date: Option<String>,
    is_mandatory: bool,
    state: State<'_, DbState>,
) -> Result<crate::models::FeeStructure, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "COMPTABLE"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;

    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();

    conn.execute(
        "INSERT INTO fee_structures (id, school_id, academic_year_id, name, amount, fee_type, applies_to, class_id, level, due_date, is_mandatory, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
        rusqlite::params![
            id, school_id, academic_year_id, name, amount, fee_type, applies_to, class_id, level, due_date, is_mandatory, now
        ]
    ).map_err(|e| format!("Erreur SQL: {}", e))?;

    let payload = serde_json::json!({
        "id": id,
        "school_id": school_id,
        "academic_year_id": academic_year_id,
        "name": name,
        "amount": amount,
        "fee_type": fee_type,
        "applies_to": applies_to,
        "class_id": class_id,
        "level": level,
        "due_date": due_date,
        "is_mandatory": is_mandatory,
        "created_at": now,
        "updated_at": now
    });

    let mutation_id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload) VALUES (?1, ?2, 'fee_structures', ?3, 'INSERT', ?4)",
        rusqlite::params![mutation_id, school_id, id, payload.to_string()]
    ).unwrap_or(0);

    conn.execute(
        "INSERT INTO audit_logs (id, school_id, action, entity_type, new_data) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![uuid::Uuid::new_v4().to_string(), school_id, "CREATE_FEE", "fee_structures", payload.to_string()]
    ).unwrap_or(0);

    let class_name = if let Some(cid) = &class_id {
        conn.query_row(
            "SELECT name FROM classes WHERE id = ?1",
            rusqlite::params![cid],
            |r| r.get(0),
        )
        .unwrap_or(None)
    } else {
        None
    };

    Ok(crate::models::FeeStructure {
        id,
        school_id,
        academic_year_id,
        name,
        amount,
        fee_type,
        applies_to,
        class_id,
        level,
        due_date,
        is_mandatory,
        class_name,
    })
}

#[tauri::command]
pub fn delete_fee_structure(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "COMPTABLE"])?;

    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM payments WHERE fee_structure_id = ?1 AND status = 'VALID'",
            rusqlite::params![id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if count > 0 {
        return Err("Impossible de supprimer : des paiements valides y sont attachés.".into());
    }

    conn.execute(
        "DELETE FROM fee_structures WHERE id = ?1 AND school_id = ?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;

    let payload = serde_json::json!({ "id": id, "school_id": school_id });
    let mutation_id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload) VALUES (?1, ?2, 'fee_structures', ?3, 'DELETE', ?4)",
        rusqlite::params![mutation_id, school_id, id, payload.to_string()]
    ).unwrap_or(0);

    Ok(())
}

#[tauri::command]
pub fn update_fee_structure(
    id: String,
    school_id: String,
    name: String,
    amount: i64,
    due_date: Option<String>,
    is_mandatory: bool,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "COMPTABLE"])?;

    let now = chrono::Utc::now().to_rfc3339();

    conn.execute(
        "UPDATE fee_structures SET name = ?1, amount = ?2, due_date = ?3, is_mandatory = ?4, updated_at = ?5
         WHERE id = ?6 AND school_id = ?7",
        rusqlite::params![name, amount, due_date, is_mandatory, now, id, school_id]
    ).map_err(|e| e.to_string())?;

    // Create a generic payload to sync the update
    let payload = serde_json::json!({
        "id": id,
        "school_id": school_id,
        "name": name,
        "amount": amount,
        "due_date": due_date,
        "is_mandatory": is_mandatory,
        "updated_at": now
    });

    let mutation_id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload) VALUES (?1, ?2, 'fee_structures', ?3, 'UPDATE', ?4)",
        rusqlite::params![mutation_id, school_id, id, payload.to_string()]
    ).unwrap_or(0);

    Ok(())
}

#[tauri::command]
pub fn get_student_payments(
    school_id: String,
    academic_year_id: String,
    student_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::Payment>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE", "COMPTABLE"])?;
    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.school_id, p.academic_year_id, p.enrollment_id, p.student_id,
                p.fee_structure_id, p.amount, p.payment_date, p.payment_method, p.reference,
                p.receipt_number, p.notes, p.recorded_by, p.status, p.cancelled_at, p.cancel_reason,
                f.name as fee_name
         FROM payments p
         LEFT JOIN fee_structures f ON p.fee_structure_id = f.id
         WHERE p.school_id = ?1 AND p.academic_year_id = ?2 AND p.student_id = ?3
         ORDER BY p.payment_date DESC, p.created_at DESC",
        )
        .map_err(|e| e.to_string())?;

    let iter = stmt
        .query_map(
            rusqlite::params![school_id, academic_year_id, student_id],
            |row| {
                Ok(crate::models::Payment {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    academic_year_id: row.get(2)?,
                    enrollment_id: row.get(3)?,
                    student_id: row.get(4)?,
                    fee_structure_id: row.get(5)?,
                    amount: row.get(6)?,
                    payment_date: row.get(7)?,
                    payment_method: row.get(8)?,
                    reference: row.get(9)?,
                    receipt_number: row.get(10)?,
                    notes: row.get(11)?,
                    recorded_by: row.get(12)?,
                    status: row.get(13)?,
                    cancelled_at: row.get(14)?,
                    cancel_reason: row.get(15)?,
                    fee_name: row.get(16)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;

    let mut res = Vec::new();
    for item in iter {
        if let Ok(p) = item {
            res.push(p);
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn get_student_financial_summary(
    school_id: String,
    academic_year_id: String,
    student_id: String,
    state: State<'_, DbState>,
) -> Result<crate::models::StudentFinancialSummary, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE", "COMPTABLE"])?;
    // 1. Fetch enrollment and class
    let (enrollment_id, class_id, first_name, last_name, class_name) = conn.query_row(
        "SELECT e.id, e.class_id, s.first_name, s.last_name, c.name
         FROM enrollments e
         JOIN students s ON e.student_id = s.id
         JOIN classes c ON e.class_id = c.id
         WHERE e.school_id = ?1 AND e.academic_year_id = ?2 AND e.student_id = ?3 AND e.status = 'ACTIVE'",
        rusqlite::params![school_id, academic_year_id, student_id],
        |row| Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?
        ))
    ).map_err(|_| "Inscription active introuvable pour cet élève dans cette année scolaire.".to_string())?;

    // 2. Calculate Total Due
    let total_due: i64 = conn
        .query_row(
            "SELECT SUM(amount) FROM fee_structures 
         WHERE school_id = ?1 AND academic_year_id = ?2 
         AND (applies_to = 'ALL' OR (applies_to = 'CLASS' AND class_id = ?3))",
            rusqlite::params![school_id, academic_year_id, class_id],
            |row| row.get(0),
        )
        .unwrap_or(0);

    // 3. Calculate Total Paid
    let total_paid: i64 = conn.query_row(
        "SELECT SUM(amount) FROM payments
         WHERE school_id = ?1 AND academic_year_id = ?2 AND enrollment_id = ?3 AND status = 'VALID'",
        rusqlite::params![school_id, academic_year_id, enrollment_id],
        |row| row.get(0)
    ).unwrap_or(0);

    let remaining_balance = total_due - total_paid;
    let status = if remaining_balance <= 0 {
        "SOLDE"
    } else if total_paid > 0 {
        "PARTIEL"
    } else {
        "IMPAYE"
    };

    Ok(crate::models::StudentFinancialSummary {
        student_id,
        enrollment_id,
        first_name,
        last_name,
        class_name,
        total_due,
        total_paid,
        remaining_balance,
        status: status.to_string(),
    })
}

#[tauri::command]
pub fn create_payment(
    school_id: String,
    academic_year_id: String,
    enrollment_id: String,
    student_id: String,
    fee_structure_id: Option<String>,
    amount: i64,
    payment_method: String,
    reference: Option<String>,
    notes: Option<String>,
    _recorded_by: Option<String>,
    state: State<'_, DbState>,
) -> Result<crate::models::Payment, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let sess =
        crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "COMPTABLE", "SECRETAIRE"])?;
    let recorded_by = sess.user_id;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;

    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let payment_date = chrono::Utc::now().naive_local().date().to_string();

    // Generate receipt number (basic version: RECU-YYYYMMDD-ID)
    let receipt_number = format!(
        "RECU-{}-{}",
        chrono::Utc::now().format("%Y%m%d"),
        &id[..6].to_uppercase()
    );

    conn.execute(
        "INSERT INTO payments (id, school_id, academic_year_id, enrollment_id, student_id, fee_structure_id, amount, payment_date, payment_method, reference, receipt_number, notes, recorded_by, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'VALID', ?14, ?14)",
        rusqlite::params![
            id, school_id, academic_year_id, enrollment_id, student_id, fee_structure_id, amount, payment_date, payment_method, reference, receipt_number, notes, recorded_by, now
        ]
    ).map_err(|e| format!("Erreur SQL: {}", e))?;

    let payload = serde_json::json!({
        "id": id,
        "school_id": school_id,
        "academic_year_id": academic_year_id,
        "enrollment_id": enrollment_id,
        "student_id": student_id,
        "fee_structure_id": fee_structure_id,
        "amount": amount,
        "payment_date": payment_date,
        "payment_method": payment_method,
        "reference": reference,
        "receipt_number": receipt_number,
        "notes": notes,
        "recorded_by": recorded_by,
        "status": "VALID",
        "created_at": now,
        "updated_at": now
    });

    let mutation_id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload) VALUES (?1, ?2, 'payments', ?3, 'INSERT', ?4)",
        rusqlite::params![mutation_id, school_id, id, payload.to_string()]
    ).unwrap_or(0);

    conn.execute(
        "INSERT INTO audit_logs (id, school_id, action, entity_type, new_data) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![uuid::Uuid::new_v4().to_string(), school_id, "CREATE_PAYMENT", "payments", payload.to_string()]
    ).unwrap_or(0);

    let fee_name = if let Some(fid) = &fee_structure_id {
        conn.query_row(
            "SELECT name FROM fee_structures WHERE id = ?1",
            rusqlite::params![fid],
            |r| r.get(0),
        )
        .unwrap_or(None)
    } else {
        None
    };

    Ok(crate::models::Payment {
        id,
        school_id,
        academic_year_id,
        enrollment_id,
        student_id,
        fee_structure_id,
        amount,
        payment_date,
        payment_method,
        reference,
        receipt_number,
        notes,
        recorded_by,
        status: "VALID".to_string(),
        cancelled_at: None,
        cancel_reason: None,
        fee_name,
    })
}

#[tauri::command(async)]
pub fn get_financial_dashboard(
    school_id: String,
    academic_year_id: String,
    state: State<'_, DbState>,
) -> Result<crate::models::FinancialDashboard, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "COMPTABLE"])?;
    build_financial_dashboard(&conn, &school_id, &academic_year_id)
}

fn build_financial_dashboard(
    conn: &rusqlite::Connection,
    school_id: &str,
    academic_year_id: &str,
) -> Result<crate::models::FinancialDashboard, String> {
    // Solde de chaque inscription active : dû (frais globaux + frais de sa classe)
    // moins encaissé (paiements VALID rattachés à l'inscription).
    // La règle de calcul est volontairement identique à get_student_financial_summary.
    const BALANCES_CTE: &str = "
        WITH all_fees AS (
            SELECT COALESCE(SUM(amount), 0) AS amount
            FROM fee_structures
            WHERE school_id = ?1 AND academic_year_id = ?2 AND applies_to = 'ALL'
        ),
        class_fees AS (
            SELECT class_id, SUM(amount) AS amount
            FROM fee_structures
            WHERE school_id = ?1 AND academic_year_id = ?2
              AND applies_to IN ('CLASS', 'LEVEL') AND class_id IS NOT NULL
            GROUP BY class_id
        ),
        enrolled AS (
            SELECT e.id AS enrollment_id, e.student_id, e.class_id,
                   s.first_name, s.last_name,
                   COALESCE(c.name, 'Sans classe') AS class_name
            FROM enrollments e
            JOIN students s ON s.id = e.student_id
            LEFT JOIN classes c ON c.id = e.class_id
            WHERE e.school_id = ?1 AND e.academic_year_id = ?2 AND e.status = 'ACTIVE'
        ),
        paid AS (
            SELECT enrollment_id, SUM(amount) AS amount
            FROM payments
            WHERE school_id = ?1 AND academic_year_id = ?2 AND status = 'VALID'
            GROUP BY enrollment_id
        ),
        balances AS (
            SELECT en.enrollment_id, en.student_id, en.first_name, en.last_name,
                   en.class_name, en.class_id,
                   (SELECT amount FROM all_fees)
                     + COALESCE((SELECT amount FROM class_fees WHERE class_id = en.class_id), 0) AS total_due,
                   COALESCE(paid.amount, 0) AS total_paid
            FROM enrolled en
            LEFT JOIN paid ON paid.enrollment_id = en.enrollment_id
        )
    ";

    // 1. Totaux + répartition des situations
    let (total_due, total_paid, student_count, settled_count, partial_count, unpaid_count): (i64, i64, i64, i64, i64, i64) = conn.query_row(
        &format!("{} SELECT COALESCE(SUM(total_due), 0), COALESCE(SUM(total_paid), 0), COUNT(*), \
            COALESCE(SUM(CASE WHEN total_due - total_paid <= 0 THEN 1 ELSE 0 END), 0), \
            COALESCE(SUM(CASE WHEN total_due - total_paid > 0 AND total_paid > 0 THEN 1 ELSE 0 END), 0), \
            COALESCE(SUM(CASE WHEN total_paid <= 0 THEN 1 ELSE 0 END), 0) \
            FROM balances", BALANCES_CTE),
        rusqlite::params![school_id, academic_year_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?))
    ).map_err(|e| e.to_string())?;

    // 2. Répartition par classe
    let mut stmt = conn
        .prepare(&format!(
            "{} \
        SELECT class_id, class_name, COUNT(*), \
               COALESCE(SUM(total_due), 0), COALESCE(SUM(total_paid), 0), \
               COALESCE(SUM(total_due - total_paid), 0) \
        FROM balances GROUP BY class_id, class_name \
        ORDER BY class_name ASC",
            BALANCES_CTE
        ))
        .map_err(|e| e.to_string())?;

    let mut by_class = Vec::new();
    let rows = stmt
        .query_map(rusqlite::params![school_id, academic_year_id], |row| {
            Ok(crate::models::ClassFinancialStat {
                class_id: row.get(0)?,
                class_name: row.get(1)?,
                student_count: row.get(2)?,
                total_due: row.get(3)?,
                total_paid: row.get(4)?,
                remaining_balance: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    for r in rows {
        if let Ok(item) = r {
            by_class.push(item);
        }
    }
    drop(stmt);

    // 3. Élèves avec reliquat (les plus endettés d'abord)
    let mut stmt = conn
        .prepare(&format!(
            "{} \
        SELECT student_id, enrollment_id, first_name, last_name, class_name, \
               total_due, total_paid, total_due - total_paid, \
               CASE WHEN total_due - total_paid <= 0 THEN 'SOLDE' \
                    WHEN total_paid > 0 THEN 'PARTIEL' ELSE 'IMPAYE' END \
        FROM balances WHERE total_due - total_paid > 0 \
        ORDER BY (total_due - total_paid) DESC, last_name ASC \
        LIMIT 100",
            BALANCES_CTE
        ))
        .map_err(|e| e.to_string())?;

    let mut debtors = Vec::new();
    let rows = stmt
        .query_map(rusqlite::params![school_id, academic_year_id], |row| {
            Ok(crate::models::StudentBalance {
                student_id: row.get(0)?,
                enrollment_id: row.get(1)?,
                first_name: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                last_name: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                class_name: row.get(4)?,
                total_due: row.get(5)?,
                total_paid: row.get(6)?,
                remaining_balance: row.get(7)?,
                status: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    for r in rows {
        if let Ok(item) = r {
            debtors.push(item);
        }
    }
    drop(stmt);

    // 4. Répartition des encaissements par mode de paiement
    let mut stmt = conn
        .prepare(
            "SELECT payment_method, COALESCE(SUM(amount), 0), COUNT(*) FROM payments \
         WHERE school_id = ?1 AND academic_year_id = ?2 AND status = 'VALID' \
         GROUP BY payment_method ORDER BY SUM(amount) DESC",
        )
        .map_err(|e| e.to_string())?;

    let mut by_method = Vec::new();
    let rows = stmt
        .query_map(rusqlite::params![school_id, academic_year_id], |row| {
            Ok(crate::models::MethodStat {
                method: row.get(0)?,
                amount: row.get(1)?,
                payment_count: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;
    for r in rows {
        if let Ok(item) = r {
            by_method.push(item);
        }
    }
    drop(stmt);

    // 5. Paiements annulés
    let cancelled_payment_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM payments WHERE school_id = ?1 AND academic_year_id = ?2 AND status = 'CANCELLED'",
        rusqlite::params![school_id, academic_year_id],
        |row| row.get(0)
    ).unwrap_or(0);

    let recovery_rate = if total_due > 0 {
        (total_paid as f64 / total_due as f64) * 100.0
    } else {
        0.0
    };

    Ok(crate::models::FinancialDashboard {
        total_due,
        total_paid,
        remaining_balance: total_due - total_paid,
        recovery_rate,
        student_count,
        settled_count,
        partial_count,
        unpaid_count,
        cancelled_payment_count,
        by_class,
        by_method,
        debtors,
    })
}

#[tauri::command]
pub fn cancel_payment(
    id: String,
    school_id: String,
    cancel_reason: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "COMPTABLE"])?;

    let now = chrono::Utc::now().to_rfc3339();

    let updated = conn.execute(
        "UPDATE payments SET status = 'CANCELLED', cancelled_at = ?1, cancel_reason = ?2, updated_at = ?1
         WHERE id = ?3 AND school_id = ?4 AND status = 'VALID'",
        rusqlite::params![now, cancel_reason, id, school_id]
    ).map_err(|e| e.to_string())?;

    if updated == 0 {
        return Err("Paiement introuvable ou déjà annulé.".to_string());
    }

    let payload = serde_json::json!({
        "id": id,
        "school_id": school_id,
        "status": "CANCELLED",
        "cancelled_at": now,
        "cancel_reason": cancel_reason,
        "updated_at": now
    });

    let mutation_id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload) VALUES (?1, ?2, 'payments', ?3, 'UPDATE', ?4)",
        rusqlite::params![mutation_id, school_id, id, payload.to_string()]
    ).unwrap_or(0);

    conn.execute(
        "INSERT INTO audit_logs (id, school_id, action, entity_type, new_data) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![uuid::Uuid::new_v4().to_string(), school_id, "CANCEL_PAYMENT", "payments", payload.to_string()]
    ).unwrap_or(0);

    Ok(())
}

// ============================================================
// SESSION 5 : MODULE PÉDAGOGIQUE (Notes & Résultats)
// ============================================================

// ── Helpers internes ────────────────────────────────────────

/// Calcule l'appréciation textuelle à partir d'une moyenne sur 20.
fn appreciation(avg: f64) -> String {
    match avg as u32 {
        18..=20 => "Excellent".into(),
        15..=17 => "Bien".into(),
        12..=14 => "Assez Bien".into(),
        10..=11 => "Passable".into(),
        _ => "Insuffisant".into(),
    }
}

pub(crate) fn normalized_grade_score(score: f64, is_absent: bool) -> f64 {
    if is_absent {
        0.0
    } else {
        score
    }
}

const RANK_EPSILON: f64 = 1e-9;

fn same_average(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => (x - y).abs() <= RANK_EPSILON,
        _ => false,
    }
}

fn competition_ranks(averages: &[Option<f64>]) -> Vec<i64> {
    if averages.is_empty() {
        return Vec::new();
    }
    if averages.iter().all(|a| a.is_none()) {
        return vec![0; averages.len()];
    }

    let mut order: Vec<usize> = (0..averages.len()).collect();
    order.sort_by(|&a, &b| match (averages[a], averages[b]) {
        (Some(x), Some(y)) => y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });

    let mut ranks = vec![0_i64; averages.len()];
    let mut rank = 1_i64;
    let mut previous = averages[order[0]];
    for (idx, &i) in order.iter().enumerate() {
        if idx > 0 && !same_average(previous, averages[i]) {
            rank = idx as i64 + 1;
            previous = averages[i];
        }
        ranks[i] = rank;
    }
    ranks
}

fn grade_on20_sql(alias: &str) -> String {
    format!(
        "CASE WHEN {a}.is_absent = 1 THEN 0.0 ELSE {a}.score / NULLIF({a}.max_score, 0.0) * 20.0 END",
        a = alias
    )
}

fn grade_evaluable_sql(alias: &str) -> String {
    format!("({a}.is_absent = 1 OR {a}.max_score > 0)", a = alias)
}

// ── SUBJECTS ────────────────────────────────────────────────

#[tauri::command]
pub fn get_subjects(
    school_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::Subject>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
    )?;
    let mut stmt = conn.prepare(
        "SELECT id, school_id, name, code, color FROM subjects WHERE school_id = ?1 ORDER BY name"
    ).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![school_id], |row| {
            Ok(crate::models::Subject {
                id: row.get(0)?,
                school_id: row.get(1)?,
                name: row.get(2)?,
                code: row.get(3)?,
                color: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for r in rows {
        if let Ok(s) = r {
            res.push(s);
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn create_subject(
    school_id: String,
    name: String,
    code: String,
    color: Option<String>,
    state: State<'_, DbState>,
) -> Result<crate::models::Subject, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO subjects (id, school_id, name, code, color, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
        rusqlite::params![id, school_id, name, code, color, now]
    ).map_err(|e| format!("Erreur SQL: {}", e))?;
    let payload = serde_json::json!({"id":id,"school_id":school_id,"name":name,"code":code,"color":color,"created_at":now,"updated_at":now});
    enqueue_entity(&conn, "subjects", &school_id, &id);
    conn.execute(
        "INSERT INTO audit_logs (id, school_id, action, entity_type, new_data) VALUES (?1,?2,'CREATE_SUBJECT','subjects',?3)",
        rusqlite::params![uuid::Uuid::new_v4().to_string(), school_id, payload.to_string()]
    ).unwrap_or(0);
    Ok(crate::models::Subject {
        id,
        school_id,
        name,
        code,
        color,
    })
}

#[tauri::command]
pub fn update_subject(
    id: String,
    school_id: String,
    name: String,
    code: String,
    color: Option<String>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE subjects SET name=?1, code=?2, color=?3, updated_at=?4 WHERE id=?5 AND school_id=?6",
        rusqlite::params![name, code, color, now, id, school_id]
    ).map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "subjects", &school_id, &id);
    Ok(())
}

#[tauri::command]
pub fn delete_subject(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM grades g JOIN class_subjects cs ON g.class_subject_id = cs.id WHERE cs.subject_id = ?1",
        rusqlite::params![id], |r| r.get(0)
    ).unwrap_or(0);
    if count > 0 {
        return Err("Impossible de supprimer : des notes existent pour cette matière.".into());
    }
    conn.execute(
        "DELETE FROM subjects WHERE id=?1 AND school_id=?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ── CLASS SUBJECTS ───────────────────────────────────────────

#[tauri::command]
pub fn get_class_subjects(
    school_id: String,
    academic_year_id: String,
    class_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::ClassSubject>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let mut stmt = conn
        .prepare(
            "SELECT cs.id, cs.school_id, cs.academic_year_id, cs.class_id, cs.subject_id,
                cs.teacher_id, cs.coefficient,
                s.name, s.code, c.name,
                (st.prenoms || ' ' || st.nom),
                cs.weekly_hours, cs.subject_type, cs.is_mandatory, cs.order_index, cs.color_icon
         FROM class_subjects cs
         JOIN subjects s ON cs.subject_id = s.id
         JOIN classes c ON cs.class_id = c.id
         LEFT JOIN staff st ON cs.teacher_id = st.id AND st.school_id = cs.school_id
         WHERE cs.school_id=?1 AND cs.academic_year_id=?2 AND cs.class_id=?3
         ORDER BY s.name",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(
            rusqlite::params![school_id, academic_year_id, class_id],
            |row| {
                let is_mandatory_int: Option<i64> = row.get(13)?;
                Ok(crate::models::ClassSubject {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    academic_year_id: row.get(2)?,
                    class_id: row.get(3)?,
                    subject_id: row.get(4)?,
                    teacher_id: row.get(5)?,
                    coefficient: row.get(6)?,
                    subject_name: row.get(7)?,
                    subject_code: row.get(8)?,
                    class_name: row.get(9)?,
                    teacher_name: row.get(10)?,
                    weekly_hours: row.get(11)?,
                    subject_type: row.get(12)?,
                    is_mandatory: is_mandatory_int.map(|v| v != 0),
                    order_index: row.get(14)?,
                    color_icon: row.get(15)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for r in rows {
        match r {
            Ok(cs) => res.push(cs),
            Err(e) => return Err(format!("Error mapping row: {:?}", e)),
        }
    }
    Ok(res)
}

/// Retourne toutes les affectations (matière + classe) d'un professeur donné
/// pour une année scolaire. Utilisé pour restreindre l'accès du professeur à
/// ses seules classes et matières.
#[tauri::command]
pub fn get_teacher_class_subjects(
    school_id: String,
    academic_year_id: String,
    teacher_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::ClassSubject>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let sess = crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let teacher_id = scoped_pedagogical_teacher_id(&conn, &sess, &school_id, Some(&teacher_id))?
        .ok_or_else(|| {
            "Accès refusé : aucune fiche professeur n'est liée à ce compte.".to_string()
        })?;
    let mut stmt = conn
        .prepare(
            "SELECT cs.id, cs.school_id, cs.academic_year_id, cs.class_id, cs.subject_id,
                cs.teacher_id, cs.coefficient,
                s.name, s.code, c.name,
                (st.prenoms || ' ' || st.nom),
                cs.weekly_hours, cs.subject_type, cs.is_mandatory, cs.order_index, cs.color_icon
         FROM class_subjects cs
         JOIN subjects s ON cs.subject_id = s.id
         JOIN classes c ON cs.class_id = c.id
         LEFT JOIN staff st ON cs.teacher_id = st.id AND st.school_id = cs.school_id
         WHERE cs.school_id=?1 AND cs.academic_year_id=?2 AND cs.teacher_id=?3
         ORDER BY c.name, s.name",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(
            rusqlite::params![school_id, academic_year_id, teacher_id],
            |row| {
                let is_mandatory_int: Option<i64> = row.get(13)?;
                Ok(crate::models::ClassSubject {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    academic_year_id: row.get(2)?,
                    class_id: row.get(3)?,
                    subject_id: row.get(4)?,
                    teacher_id: row.get(5)?,
                    coefficient: row.get(6)?,
                    subject_name: row.get(7)?,
                    subject_code: row.get(8)?,
                    class_name: row.get(9)?,
                    teacher_name: row.get(10)?,
                    weekly_hours: row.get(11)?,
                    subject_type: row.get(12)?,
                    is_mandatory: is_mandatory_int.map(|v| v != 0),
                    order_index: row.get(14)?,
                    color_icon: row.get(15)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for r in rows {
        match r {
            Ok(cs) => res.push(cs),
            Err(e) => return Err(format!("Error mapping row: {:?}", e)),
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn assign_subject_to_class(
    school_id: String,
    academic_year_id: String,
    class_id: String,
    subject_id: String,
    teacher_id: Option<String>,
    coefficient: f64,
    weekly_hours: Option<f64>,
    subject_type: Option<String>,
    is_mandatory: Option<bool>,
    order_index: Option<i64>,
    color_icon: Option<String>,
    state: State<'_, DbState>,
) -> Result<crate::models::ClassSubject, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;

    // Check if the subject is already assigned to this class for the given academic year
    let existing: Result<String, _> = conn.query_row(
        "SELECT id FROM class_subjects WHERE academic_year_id=?1 AND class_id=?2 AND subject_id=?3",
        rusqlite::params![academic_year_id, class_id, subject_id],
        |row| row.get(0),
    );
    if existing.is_ok() {
        return Err("Cette matière est déjà affectée à cette classe.".to_string());
    }

    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO class_subjects (id, school_id, academic_year_id, class_id, subject_id, teacher_id, coefficient, weekly_hours, subject_type, is_mandatory, order_index, color_icon, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13)",
        rusqlite::params![id, school_id, academic_year_id, class_id, subject_id, teacher_id, coefficient, weekly_hours, subject_type, is_mandatory.map(|v| if v { 1 } else { 0 }), order_index, color_icon, now]
    ).map_err(|e| format!("Erreur SQL: {}", e))?;
    enqueue_entity(&conn, "class_subjects", &school_id, &id);
    let subject_name: Option<String> = conn
        .query_row(
            "SELECT name FROM subjects WHERE id=?1",
            rusqlite::params![subject_id],
            |r| r.get(0),
        )
        .unwrap_or(None);
    let subject_code: Option<String> = conn
        .query_row(
            "SELECT code FROM subjects WHERE id=?1",
            rusqlite::params![subject_id],
            |r| r.get(0),
        )
        .unwrap_or(None);
    let class_name: Option<String> = conn
        .query_row(
            "SELECT name FROM classes WHERE id=?1",
            rusqlite::params![class_id],
            |r| r.get(0),
        )
        .unwrap_or(None);
    Ok(crate::models::ClassSubject {
        id,
        school_id,
        academic_year_id,
        class_id,
        subject_id,
        teacher_id,
        coefficient,
        weekly_hours,
        subject_type,
        is_mandatory,
        order_index,
        color_icon,
        subject_name,
        subject_code,
        class_name,
        teacher_name: None,
    })
}

#[tauri::command]
pub fn update_class_subject(
    id: String,
    school_id: String,
    coefficient: f64,
    teacher_id: Option<String>,
    weekly_hours: Option<f64>,
    subject_type: Option<String>,
    is_mandatory: Option<bool>,
    order_index: Option<i64>,
    color_icon: Option<String>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE class_subjects SET coefficient=?1, teacher_id=?2, weekly_hours=?3, subject_type=?4, is_mandatory=?5, order_index=?6, color_icon=?7, updated_at=?8 WHERE id=?9 AND school_id=?10",
        rusqlite::params![coefficient, teacher_id, weekly_hours, subject_type, is_mandatory.map(|v| if v { 1 } else { 0 }), order_index, color_icon, now, id, school_id]
    ).map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "class_subjects", &school_id, &id);
    Ok(())
}

#[tauri::command]
pub fn remove_class_subject(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM grades WHERE class_subject_id=?1",
            rusqlite::params![id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if count > 0 {
        return Err("Impossible de retirer cette matière : des notes y sont attachées.".into());
    }
    conn.execute(
        "DELETE FROM class_subjects WHERE id=?1 AND school_id=?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "class_subjects", &school_id, &id);
    Ok(())
}

// ── GRADING PERIODS ──────────────────────────────────────────

#[tauri::command]
pub fn get_grading_periods(
    school_id: String,
    academic_year_id: String,
    class_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::GradingPeriod>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;

    let mut query = "SELECT id, school_id, academic_year_id, class_id, name, period_order, start_date, end_date, is_active
         FROM grading_periods WHERE school_id=?1 AND academic_year_id=?2".to_string();

    if class_id.is_some() {
        query.push_str(" AND class_id=?3");
    }
    query.push_str(" ORDER BY period_order");

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;

    let params: Vec<&dyn rusqlite::ToSql> = if let Some(ref cid) = class_id {
        vec![&school_id, &academic_year_id, cid]
    } else {
        vec![&school_id, &academic_year_id]
    };

    let rows = stmt
        .query_map(params.as_slice(), |row| {
            Ok(crate::models::GradingPeriod {
                id: row.get(0)?,
                school_id: row.get(1)?,
                academic_year_id: row.get(2)?,
                class_id: row.get(3)?,
                name: row.get(4)?,
                period_order: row.get(5)?,
                start_date: row.get(6)?,
                end_date: row.get(7)?,
                is_active: row.get::<_, i64>(8)? != 0,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut res = Vec::new();
    for r in rows {
        if let Ok(p) = r {
            res.push(p);
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn create_grading_period(
    school_id: String,
    academic_year_id: String,
    class_id: Option<String>,
    name: String,
    period_order: i64,
    start_date: Option<String>,
    end_date: Option<String>,
    state: State<'_, DbState>,
) -> Result<crate::models::GradingPeriod, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO grading_periods (id, school_id, academic_year_id, class_id, name, period_order, start_date, end_date, is_active, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,1,?9,?9)",
        rusqlite::params![id, school_id, academic_year_id, class_id, name, period_order, start_date, end_date, now]
    ).map_err(|e| format!("Erreur SQL: {}", e))?;
    enqueue_entity(&conn, "grading_periods", &school_id, &id);
    Ok(crate::models::GradingPeriod {
        id,
        school_id,
        academic_year_id,
        class_id,
        name,
        period_order,
        start_date,
        end_date,
        is_active: true,
    })
}

#[tauri::command]
pub fn update_grading_period(
    id: String,
    school_id: String,
    class_id: Option<String>,
    name: String,
    period_order: i64,
    start_date: Option<String>,
    end_date: Option<String>,
    is_active: bool,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE grading_periods SET class_id=?1, name=?2, period_order=?3, start_date=?4, end_date=?5, is_active=?6, updated_at=?7 WHERE id=?8 AND school_id=?9",
        rusqlite::params![class_id, name, period_order, start_date, end_date, is_active, now, id, school_id]
    ).map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "grading_periods", &school_id, &id);
    Ok(())
}

#[tauri::command]
pub fn delete_grading_period(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    conn.execute(
        "DELETE FROM grading_periods WHERE id=?1 AND school_id=?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;
    let payload = serde_json::json!({ "id": id });
    let _ = record_mutation(&conn, &school_id, "grading_periods", &id, "DELETE", &payload);
    Ok(())
}
// Activation de toutes les périodes existantes (fix de migration is_active=0)
#[tauri::command]
pub fn activate_all_grading_periods(
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    conn.execute(
        "UPDATE grading_periods SET is_active=1 WHERE school_id=?1",
        rusqlite::params![school_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ── GRADE TYPES ──────────────────────────────────────────────

#[tauri::command]
pub fn get_grade_types(
    school_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::GradeType>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let mut stmt = conn.prepare(
        "SELECT id, school_id, name, max_score FROM grade_types WHERE school_id=?1 ORDER BY name"
    ).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![school_id], |row| {
            Ok(crate::models::GradeType {
                id: row.get(0)?,
                school_id: row.get(1)?,
                name: row.get(2)?,
                max_score: row.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for r in rows {
        if let Ok(g) = r {
            res.push(g);
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn create_grade_type(
    school_id: String,
    name: String,
    max_score: f64,
    state: State<'_, DbState>,
) -> Result<crate::models::GradeType, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO grade_types (id, school_id, name, max_score, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
        rusqlite::params![id, school_id, name, max_score, now]
    ).map_err(|e| format!("Erreur SQL: {}", e))?;
    enqueue_entity(&conn, "grade_types", &school_id, &id);
    Ok(crate::models::GradeType {
        id,
        school_id,
        name,
        max_score,
    })
}

#[tauri::command]
pub fn update_grade_type(
    id: String,
    school_id: String,
    name: String,
    max_score: f64,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE grade_types SET name=?1, max_score=?2, updated_at=?3 WHERE id=?4 AND school_id=?5",
        rusqlite::params![name, max_score, now, id, school_id],
    )
    .map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "grade_types", &school_id, &id);
    Ok(())
}

// ── GRADES ───────────────────────────────────────────────────

#[tauri::command]
pub fn get_grades_by_class(
    school_id: String,
    academic_year_id: String,
    class_subject_id: String,
    grading_period_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::Grade>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let mut stmt = conn
        .prepare(
            "SELECT g.id, g.school_id, g.academic_year_id, g.enrollment_id, g.student_id,
                g.class_subject_id, g.grading_period_id, g.grade_type_id,
                CASE WHEN g.is_absent = 1 THEN 0.0 ELSE g.score END AS score,
                g.max_score, g.evaluation_date, g.notes, g.recorded_by, g.is_absent,
                st.first_name, st.last_name, s.name, gt.name
         FROM grades g
         JOIN students st ON g.student_id = st.id
         JOIN class_subjects cs ON g.class_subject_id = cs.id
         JOIN subjects s ON cs.subject_id = s.id
         JOIN grade_types gt ON g.grade_type_id = gt.id
         WHERE g.school_id=?1 AND g.academic_year_id=?2
           AND g.class_subject_id=?3 AND g.grading_period_id=?4
         ORDER BY st.last_name, st.first_name, g.evaluation_date",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(
            rusqlite::params![
                school_id,
                academic_year_id,
                class_subject_id,
                grading_period_id
            ],
            |row| {
                Ok(crate::models::Grade {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    academic_year_id: row.get(2)?,
                    enrollment_id: row.get(3)?,
                    student_id: row.get(4)?,
                    class_subject_id: row.get(5)?,
                    grading_period_id: row.get(6)?,
                    grade_type_id: row.get(7)?,
                    score: row.get(8)?,
                    max_score: row.get(9)?,
                    evaluation_date: row.get(10)?,
                    notes: row.get(11)?,
                    recorded_by: row.get(12)?,
                    is_absent: row.get::<_, i64>(13)? != 0,
                    student_first_name: row.get(14)?,
                    student_last_name: row.get(15)?,
                    subject_name: row.get(16)?,
                    grade_type_name: row.get(17)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for r in rows {
        match r {
            Ok(g) => res.push(g),
            Err(e) => return Err(format!("Erreur lecture note: {:?}", e)),
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn get_grades_by_student(
    school_id: String,
    academic_year_id: String,
    student_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::Grade>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let sess = crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;

    // Vérifier que l'élève appartient bien à cet établissement
    let student_school: String = conn
        .query_row(
            "SELECT school_id FROM students WHERE id = ?1",
            rusqlite::params![student_id],
            |row| row.get(0),
        )
        .map_err(|_| "Élève introuvable.".to_string())?;
    if !sess.is_super_admin && student_school != sess.school_id {
        return Err("Accès refusé : cet élève n'appartient pas à votre établissement.".to_string());
    }
    if student_school != school_id {
        return Err("Cet élève n'appartient pas à cet établissement.".to_string());
    }

    let mut stmt = conn
        .prepare(
            "SELECT g.id, g.school_id, g.academic_year_id, g.enrollment_id, g.student_id,
                g.class_subject_id, g.grading_period_id, g.grade_type_id,
                CASE WHEN g.is_absent = 1 THEN 0.0 ELSE g.score END AS score,
                g.max_score, g.evaluation_date, g.notes, g.recorded_by, g.is_absent,
                st.first_name, st.last_name, s.name, gt.name
         FROM grades g
         JOIN students st ON g.student_id = st.id
         JOIN class_subjects cs ON g.class_subject_id = cs.id
         JOIN subjects s ON cs.subject_id = s.id
         JOIN grade_types gt ON g.grade_type_id = gt.id
         WHERE g.school_id=?1 AND g.academic_year_id=?2 AND g.student_id=?3
         ORDER BY g.grading_period_id, s.name, g.evaluation_date",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(
            rusqlite::params![school_id, academic_year_id, student_id],
            |row| {
                Ok(crate::models::Grade {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    academic_year_id: row.get(2)?,
                    enrollment_id: row.get(3)?,
                    student_id: row.get(4)?,
                    class_subject_id: row.get(5)?,
                    grading_period_id: row.get(6)?,
                    grade_type_id: row.get(7)?,
                    score: row.get(8)?,
                    max_score: row.get(9)?,
                    evaluation_date: row.get(10)?,
                    notes: row.get(11)?,
                    recorded_by: row.get(12)?,
                    is_absent: row.get::<_, i64>(13)? != 0,
                    student_first_name: row.get(14)?,
                    student_last_name: row.get(15)?,
                    subject_name: row.get(16)?,
                    grade_type_name: row.get(17)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for r in rows {
        if let Ok(g) = r {
            res.push(g);
        }
    }
    Ok(res)
}

fn upsert_grade_conn(
    conn: &Connection,
    school_id: &str,
    academic_year_id: &str,
    enrollment_id: &str,
    student_id: &str,
    class_subject_id: &str,
    grading_period_id: &str,
    grade_type_id: &str,
    score: f64,
    max_score: f64,
    evaluation_date: Option<String>,
    notes: Option<String>,
    recorded_by: &str,
    is_absent: bool,
    actor_roles: &[String],
) -> Result<String, String> {
    if !score.is_finite() || !max_score.is_finite() {
        return Err("La note et le barème doivent être des nombres finis.".into());
    }
    if max_score <= 0.0 {
        return Err("Le barème doit être strictement supérieur à zéro.".into());
    }
    let score = normalized_grade_score(score, is_absent);
    if score < 0.0 || score > max_score {
        return Err(format!(
            "La note doit être comprise entre 0 et {}.",
            max_score
        ));
    }

    let now = chrono::Utc::now().to_rfc3339();
    let is_admin = actor_roles.iter().any(|r| r == "DIRECTION");
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Impossible de démarrer la transaction : {}", e))?;

    let relation: Option<(
        String,
        String,
        String,
        String,
        String,
        String,
        String,
        String,
        String,
        Option<String>,
        String,
        String,
        Option<String>,
        i64,
        String,
        f64,
        String,
        String,
    )> = tx
        .query_row(
            "SELECT e.student_id, e.school_id, e.academic_year_id, e.class_id, e.status,
                st.school_id,
                cs.school_id, cs.academic_year_id, cs.class_id, cs.teacher_id,
                gp.school_id, gp.academic_year_id, gp.class_id, gp.is_active,
                gt.school_id, gt.max_score,
                ay.school_id, ay.status
           FROM enrollments e
           JOIN students st ON st.id = e.student_id
           JOIN class_subjects cs ON cs.id = ?4
           JOIN grading_periods gp ON gp.id = ?5
           JOIN grade_types gt ON gt.id = ?6
           JOIN academic_years ay ON ay.id = ?2
          WHERE e.id = ?3",
            rusqlite::params![
                school_id,
                academic_year_id,
                enrollment_id,
                class_subject_id,
                grading_period_id,
                grade_type_id
            ],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                    row.get(11)?,
                    row.get(12)?,
                    row.get(13)?,
                    row.get(14)?,
                    row.get(15)?,
                    row.get(16)?,
                    row.get(17)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;

    let relation = relation.ok_or_else(|| {
        "Inscription, élève, matière, période ou type d'évaluation introuvable.".to_string()
    })?;

    if relation.0 != student_id {
        return Err("L'élève ne correspond pas à l'inscription sélectionnée.".into());
    }
    if [
        relation.1.as_str(),
        relation.5.as_str(),
        relation.6.as_str(),
        relation.10.as_str(),
        relation.14.as_str(),
        relation.16.as_str(),
    ]
    .iter()
    .any(|s| *s != school_id)
    {
        return Err("Les données de la note n'appartiennent pas à cet établissement.".into());
    }
    if [
        relation.2.as_str(),
        relation.7.as_str(),
        relation.11.as_str(),
    ]
    .iter()
    .any(|s| *s != academic_year_id)
    {
        return Err("Les données de la note n'appartiennent pas à cette année scolaire.".into());
    }
    if relation.4 != "ACTIVE" {
        return Err("L'inscription n'est pas active pour cette année scolaire.".into());
    }
    if relation.3 != relation.8 {
        return Err("La matière n'est pas associée à la classe de l'inscription.".into());
    }
    if let Some(period_class) = relation.12.as_deref() {
        if period_class != relation.8 {
            return Err("La période n'est pas associée à la classe de la note.".into());
        }
    }
    if (relation.15 - max_score).abs() > 1e-9 {
        return Err(format!(
            "Le barème doit correspondre au type d'évaluation sélectionné ({}).",
            relation.15
        ));
    }

    match relation.17.as_str() {
        "PLANNED" | "ACTIVE" => {}
        "CLOSED" | "ARCHIVED" if !is_admin => {
            return Err("Accès refusé : l'année sélectionnée est clôturée ou archivée.".into());
        }
        "CLOSED" | "ARCHIVED" => {}
        other => return Err(format!("Statut d'année inattendu : {}.", other)),
    }

    if !is_admin {
        if relation.13 != 1 {
            return Err("Accès refusé : la période n'est pas ouverte à la saisie.".into());
        }
        let staff_id = current_staff_id_conn(&tx, recorded_by, school_id);
        let assigned: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM class_subjects
              WHERE id=?1 AND school_id=?2 AND academic_year_id=?3
                AND (teacher_id=?4 OR teacher_id=?5)
             UNION ALL
             SELECT 1 FROM teacher_assignments
              WHERE class_subject_id=?1 AND school_id=?2 AND academic_year_id=?3
                AND (teacher_id=?5 OR teacher_id=?4)
             LIMIT 1",
                rusqlite::params![
                    class_subject_id,
                    school_id,
                    academic_year_id,
                    staff_id.as_deref(),
                    recorded_by
                ],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if assigned.is_none() {
            return Err("Accès refusé : cette matière ne vous est pas attribuée.".into());
        }
    }

    let existing: Option<(String, f64, f64, i64)> = tx.query_row(
        "SELECT id, score, max_score, is_absent FROM grades
          WHERE school_id=?1 AND academic_year_id=?2 AND enrollment_id=?3
            AND student_id=?4 AND class_subject_id=?5 AND grading_period_id=?6 AND grade_type_id=?7",
        rusqlite::params![school_id, academic_year_id, enrollment_id, student_id, class_subject_id, grading_period_id, grade_type_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ).optional().map_err(|e| e.to_string())?;

    let grade_id = if let Some((eid, _, _, _)) = existing.as_ref() {
        tx.execute(
            "UPDATE grades SET score=?1, max_score=?2, evaluation_date=?3, notes=?4, recorded_by=?5, is_absent=?6, updated_at=?7 WHERE id=?8",
            rusqlite::params![score, max_score, evaluation_date, notes, recorded_by, is_absent, now, eid]
        ).map_err(|e| format!("Impossible de modifier la note : {}", e))?;
        eid.clone()
    } else {
        let new_id = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO grades (id, school_id, academic_year_id, enrollment_id, student_id, class_subject_id, grading_period_id, grade_type_id, score, max_score, evaluation_date, notes, recorded_by, is_absent, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?15)",
            rusqlite::params![new_id, school_id, academic_year_id, enrollment_id, student_id, class_subject_id, grading_period_id, grade_type_id, score, max_score, evaluation_date, notes, recorded_by, is_absent, now]
        ).map_err(|e| format!("Impossible d'enregistrer la note : {}", e))?;
        new_id
    };

    let mut payload = serde_json::json!({
        "grade_id": grade_id,
        "school_id": school_id,
        "academic_year_id": academic_year_id,
        "enrollment_id": enrollment_id,
        "student_id": student_id,
        "class_subject_id": class_subject_id,
        "grading_period_id": grading_period_id,
        "grade_type_id": grade_type_id,
        "old_score": null,
        "new_score": score,
        "old_max_score": null,
        "new_max_score": max_score,
        "old_is_absent": null,
        "new_is_absent": is_absent,
        "recorded_by": recorded_by,
        "updated_at": now,
    });
    if let Some((_, old_score, old_max_score, old_is_absent)) = existing.as_ref() {
        payload["old_score"] = serde_json::json!(old_score);
        payload["old_max_score"] = serde_json::json!(old_max_score);
        payload["old_is_absent"] = serde_json::json!(*old_is_absent != 0);
    }

    let remote_payload = remote_payload(&tx, "grades", &grade_id).map_err(|e| {
        format!(
            "Impossible de préparer la synchronisation de la note : {}",
            e
        )
    })?;
    record_mutation(
        &tx,
        school_id,
        "grades",
        &grade_id,
        "UPSERT",
        &remote_payload,
    )?;
    tx.execute(
        "INSERT INTO audit_logs (id, school_id, user_id, action, entity_type, entity_id, new_data)
         VALUES (?1,?2,?3,'UPSERT_GRADE','grades',?4,?5)",
        rusqlite::params![
            uuid::Uuid::new_v4().to_string(),
            school_id,
            recorded_by,
            grade_id,
            payload.to_string()
        ],
    )
    .map_err(|e| {
        format!(
            "Impossible de journaliser la modification de la note : {}",
            e
        )
    })?;
    tx.commit()
        .map_err(|e| format!("Impossible d'enregistrer la note : {}", e))?;

    Ok(grade_id)
}

/// Crée ou corrige une note. Une absence est toujours enregistrée avec une note à zéro.
#[tauri::command]
pub fn upsert_grade(
    school_id: String,
    academic_year_id: String,
    enrollment_id: String,
    student_id: String,
    class_subject_id: String,
    grading_period_id: String,
    grade_type_id: String,
    score: f64,
    max_score: f64,
    evaluation_date: Option<String>,
    notes: Option<String>,
    _recorded_by: Option<String>,
    is_absent: bool,
    state: State<'_, DbState>,
) -> Result<String, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let sess = crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "PROFESSEUR"])?;
    upsert_grade_conn(
        &conn,
        &school_id,
        &academic_year_id,
        &enrollment_id,
        &student_id,
        &class_subject_id,
        &grading_period_id,
        &grade_type_id,
        score,
        max_score,
        evaluation_date,
        notes,
        &sess.user_id,
        is_absent,
        &sess.roles,
    )
}

// ── MOYENNES & CLASSEMENTS ────────────────────────────────────

fn get_student_averages_conn(
    conn: &Connection,
    school_id: &str,
    academic_year_id: &str,
    enrollment_id: &str,
    grading_period_id: &str,
) -> Result<crate::models::StudentAverages, String> {
    let (student_id, first_name, last_name, enrollment_school): (String, String, String, String) = conn.query_row(
        "SELECT e.student_id, s.first_name, s.last_name, e.school_id FROM enrollments e JOIN students s ON e.student_id = s.id WHERE e.id=?1",
        rusqlite::params![enrollment_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    ).map_err(|e| e.to_string())?;

    if enrollment_school != school_id {
        return Err("Cette inscription n'appartient pas à cet établissement.".to_string());
    }

    let class_id: String = conn
        .query_row(
            "SELECT class_id FROM enrollments WHERE id=?1",
            rusqlite::params![enrollment_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;

    let mut stmt = conn.prepare(
        "SELECT cs.id, s.name, s.code, cs.coefficient FROM class_subjects cs JOIN subjects s ON cs.subject_id=s.id
         WHERE cs.school_id=?1 AND cs.academic_year_id=?2 AND cs.class_id=?3 ORDER BY s.name"
    ).map_err(|e| e.to_string())?;
    let class_subjects: Vec<(String, String, String, f64)> = stmt
        .query_map(
            rusqlite::params![school_id, academic_year_id, class_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let on20 = grade_on20_sql("g");
    let evaluable = grade_evaluable_sql("g");
    let mut subject_avgs: Vec<crate::models::SubjectAverage> = Vec::new();
    let mut weighted_sum = 0.0_f64;
    let mut coeff_sum = 0.0_f64;

    for (cs_id, s_name, s_code, coeff) in &class_subjects {
        let sql = format!(
            "SELECT {on20} FROM grades g
             WHERE g.enrollment_id=?1 AND g.class_subject_id=?2 AND g.grading_period_id=?3
               AND g.school_id=?4 AND g.academic_year_id=?5 AND {evaluable}"
        );
        let mut g_stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let grade_values: Vec<f64> = g_stmt
            .query_map(
                rusqlite::params![
                    enrollment_id,
                    cs_id,
                    grading_period_id,
                    school_id,
                    academic_year_id
                ],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let grade_count = grade_values.len() as i64;
        let avg: Option<f64> = if grade_count == 0 {
            None
        } else {
            Some(grade_values.iter().sum::<f64>() / grade_count as f64)
        };

        let class_sql = format!(
            "SELECT AVG({on20}) FROM grades g
             JOIN enrollments e ON e.id = g.enrollment_id
             JOIN class_subjects cs ON cs.id = g.class_subject_id
             WHERE g.class_subject_id=?1 AND g.grading_period_id=?2 AND g.school_id=?3 AND g.academic_year_id=?4
               AND e.class_id=?5 AND e.school_id=?3 AND e.academic_year_id=?4 AND e.status='ACTIVE'
               AND cs.class_id=?5 AND cs.school_id=?3 AND cs.academic_year_id=?4
               AND {evaluable}"
        );
        let class_avg: Option<f64> = conn
            .query_row(
                &class_sql,
                rusqlite::params![
                    cs_id,
                    grading_period_id,
                    school_id,
                    academic_year_id,
                    class_id
                ],
                |r| r.get(0),
            )
            .unwrap_or(None);

        let appr = avg.map(|a| appreciation(a)).unwrap_or_else(|| "—".into());

        if let Some(a) = avg {
            weighted_sum += a * coeff;
            coeff_sum += coeff;
        }

        subject_avgs.push(crate::models::SubjectAverage {
            class_subject_id: cs_id.clone(),
            subject_name: s_name.clone(),
            subject_code: s_code.clone(),
            coefficient: *coeff,
            average: avg,
            class_average: class_avg,
            appreciation: appr,
            grade_count,
        });
    }

    let general_average = if coeff_sum > 0.0 {
        Some(weighted_sum / coeff_sum)
    } else {
        None
    };
    let rank = get_class_rankings_conn(
        conn,
        school_id,
        academic_year_id,
        &class_id,
        grading_period_id,
    )?
    .into_iter()
    .find(|r| r.enrollment_id == enrollment_id)
    .map(|r| r.rank);

    let class_size: i64 = conn.query_row(
        "SELECT COUNT(*) FROM enrollments WHERE class_id=?1 AND academic_year_id=?2 AND status='ACTIVE' AND school_id=?3",
        rusqlite::params![class_id, academic_year_id, school_id], |r| r.get(0)
    ).unwrap_or(0);

    Ok(crate::models::StudentAverages {
        student_id,
        enrollment_id: enrollment_id.to_string(),
        first_name,
        last_name,
        grading_period_id: grading_period_id.to_string(),
        general_average,
        rank,
        class_size,
        subjects: subject_avgs,
    })
}

/// Calcule les moyennes d'un élève (par matière + générale) pour une période donnée.
#[tauri::command]
pub fn get_student_averages(
    school_id: String,
    academic_year_id: String,
    enrollment_id: String,
    grading_period_id: String,
    state: State<'_, DbState>,
) -> Result<crate::models::StudentAverages, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    get_student_averages_conn(
        &conn,
        &school_id,
        &academic_year_id,
        &enrollment_id,
        &grading_period_id,
    )
}

fn get_class_rankings_conn(
    conn: &Connection,
    school_id: &str,
    academic_year_id: &str,
    class_id: &str,
    grading_period_id: &str,
) -> Result<Vec<crate::models::ClassRankingEntry>, String> {
    let on20 = grade_on20_sql("g");
    let evaluable = grade_evaluable_sql("g");
    let sql = format!(
        "WITH student_subject_average AS (
             SELECT g.enrollment_id, g.class_subject_id, AVG({on20}) AS average_on20
             FROM grades g
             JOIN enrollments e ON e.id = g.enrollment_id
             JOIN class_subjects cs ON cs.id = g.class_subject_id
             WHERE g.school_id = ?4 AND g.academic_year_id = ?2 AND g.grading_period_id = ?3
               AND e.class_id = ?1 AND e.school_id = ?4 AND e.academic_year_id = ?2 AND e.status = 'ACTIVE'
               AND cs.class_id = ?1 AND cs.school_id = ?4 AND cs.academic_year_id = ?2
               AND {evaluable}
             GROUP BY g.enrollment_id, g.class_subject_id
         )
         SELECT e.id, e.student_id, s.first_name, s.last_name,
                SUM(ssa.average_on20 * cs.coefficient)
                  / NULLIF(SUM(CASE WHEN ssa.average_on20 IS NOT NULL THEN cs.coefficient ELSE 0 END), 0) AS gavg
         FROM enrollments e
         JOIN students s ON e.student_id = s.id
         LEFT JOIN student_subject_average ssa ON ssa.enrollment_id = e.id
         LEFT JOIN class_subjects cs ON cs.id = ssa.class_subject_id
           AND cs.class_id = ?1 AND cs.school_id = ?4 AND cs.academic_year_id = ?2
         WHERE e.class_id = ?1 AND e.academic_year_id = ?2 AND e.status = 'ACTIVE' AND e.school_id = ?4
         GROUP BY e.id, e.student_id, s.first_name, s.last_name
         ORDER BY gavg DESC NULLS LAST, s.last_name"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(
            rusqlite::params![class_id, academic_year_id, grading_period_id, school_id],
            |row| {
                let avg: Option<f64> = row.get(4)?;
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    avg,
                ))
            },
        )
        .map_err(|e| e.to_string())?;
    let rows = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let averages: Vec<Option<f64>> = rows.iter().map(|r| r.4).collect();
    let ranks = competition_ranks(&averages);
    Ok(rows
        .into_iter()
        .zip(ranks)
        .map(|(r, rank)| {
            let appr = r.4.map(|a| appreciation(a)).unwrap_or_else(|| "—".into());
            crate::models::ClassRankingEntry {
                rank,
                enrollment_id: r.0,
                student_id: r.1,
                first_name: r.2,
                last_name: r.3,
                general_average: r.4,
                appreciation: appr,
            }
        })
        .collect())
}

/// Retourne le classement complet d'une classe pour une période.
#[tauri::command]
pub fn get_class_rankings(
    school_id: String,
    academic_year_id: String,
    class_id: String,
    grading_period_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::ClassRankingEntry>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    get_class_rankings_conn(
        &conn,
        &school_id,
        &academic_year_id,
        &class_id,
        &grading_period_id,
    )
}

/// Statistiques par matière pour une classe et une période.
fn get_class_statistics_conn(
    conn: &Connection,
    school_id: &str,
    academic_year_id: &str,
    class_id: &str,
    grading_period_id: &str,
) -> Result<Vec<crate::models::SubjectStats>, String> {
    let on20 = grade_on20_sql("g");
    let evaluable = grade_evaluable_sql("g");
    let sql = format!(
        "WITH class_students AS (
             SELECT DISTINCT e.student_id
             FROM enrollments e
             WHERE e.school_id = ?1
               AND e.academic_year_id = ?2
               AND e.class_id = ?4
               AND e.status = 'ACTIVE'
         ),
         class_size AS (
             SELECT COUNT(*) AS total FROM class_students
         ),
         evaluated_grades AS (
             SELECT g.class_subject_id,
                    COUNT(*) AS grade_count,
                    AVG({on20}) AS class_average,
                    MIN({on20}) AS min_score,
                    MAX({on20}) AS max_score
             FROM grades g
             JOIN class_students e ON e.student_id = g.student_id
             JOIN class_subjects cs ON cs.id = g.class_subject_id
               AND cs.school_id = ?1 AND cs.academic_year_id = ?2 AND cs.class_id = ?4
             WHERE g.school_id = ?1
               AND g.academic_year_id = ?2
               AND g.grading_period_id = ?3
               AND {evaluable}
             GROUP BY g.class_subject_id
         ),
         student_subject_average AS (
             SELECT g.student_id, g.class_subject_id,
                    AVG({on20}) AS average_on20
             FROM grades g
             JOIN class_students e ON e.student_id = g.student_id
             JOIN class_subjects cs ON cs.id = g.class_subject_id
               AND cs.school_id = ?1 AND cs.academic_year_id = ?2 AND cs.class_id = ?4
             WHERE g.school_id = ?1
               AND g.academic_year_id = ?2
               AND g.grading_period_id = ?3
               AND {evaluable}
             GROUP BY g.student_id, g.class_subject_id
         ),
         successful_students AS (
             SELECT class_subject_id, COUNT(*) AS successful_count
             FROM student_subject_average
             WHERE average_on20 >= 10.0
             GROUP BY class_subject_id
         )
         SELECT cs.id, s.name, s.code,
                COALESCE(eg.grade_count, 0),
                eg.class_average,
                eg.min_score,
                eg.max_score,
                COALESCE(ROUND(ss.successful_count * 100.0 / NULLIF(cs_size.total, 0), 2), 0.0)
         FROM class_subjects cs
         JOIN subjects s ON s.id = cs.subject_id
         CROSS JOIN class_size cs_size
         LEFT JOIN evaluated_grades eg ON eg.class_subject_id = cs.id
         LEFT JOIN successful_students ss ON ss.class_subject_id = cs.id
         WHERE cs.school_id = ?1
           AND cs.academic_year_id = ?2
           AND cs.class_id = ?4
         ORDER BY s.name"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(
            rusqlite::params![school_id, academic_year_id, grading_period_id, class_id],
            |row| {
                Ok(crate::models::SubjectStats {
                    class_subject_id: row.get(0)?,
                    subject_name: row.get(1)?,
                    subject_code: row.get(2)?,
                    grade_count: row.get(3)?,
                    class_average: row.get(4)?,
                    min_score: row.get(5)?,
                    max_score: row.get(6)?,
                    success_rate: row.get::<_, Option<f64>>(7)?.unwrap_or(0.0),
                })
            },
        )
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_class_statistics(
    school_id: String,
    academic_year_id: String,
    class_id: String,
    grading_period_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::SubjectStats>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    get_class_statistics_conn(
        &conn,
        &school_id,
        &academic_year_id,
        &class_id,
        &grading_period_id,
    )
}

// ── RÉCAP DES NOTES (matrice élèves × matières) ──────────────

#[derive(Serialize, Deserialize, Clone)]
pub struct RecapSubjectColumn {
    pub class_subject_id: String,
    pub subject_name: String,
    pub subject_code: String,
    pub coefficient: f64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct RecapStudentRow {
    pub enrollment_id: String,
    pub student_id: String,
    pub first_name: String,
    pub last_name: String,
    pub matricule: Option<String>,
    /// Moyenne /20 par matière, clé = class_subject_id (None si aucune note).
    pub averages: std::collections::HashMap<String, Option<f64>>,
    pub general_average: Option<f64>,
    pub rank: i64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ClassNotesRecap {
    pub subjects: Vec<RecapSubjectColumn>,
    pub students: Vec<RecapStudentRow>,
}

/// Construit la matrice « récap des notes » : pour chaque élève actif d'une
/// classe et une période donnée, la moyenne par matière et la moyenne générale
/// pondérée. Si `teacher_id` est fourni, seules les matières de ce professeur
/// sont incluses (restriction d'accès des enseignants).
fn get_class_notes_recap_conn(
    conn: &Connection,
    school_id: &str,
    academic_year_id: &str,
    class_id: &str,
    grading_period_id: &str,
    teacher_id: Option<&str>,
) -> Result<ClassNotesRecap, String> {
    let subjects: Vec<RecapSubjectColumn> = if let Some(tid) = teacher_id {
        let mut stmt = conn.prepare(
            "SELECT cs.id, s.name, s.code, cs.coefficient
             FROM class_subjects cs JOIN subjects s ON cs.subject_id = s.id
             WHERE cs.school_id=?1 AND cs.academic_year_id=?2 AND cs.class_id=?3 AND cs.teacher_id=?4
             ORDER BY s.name"
        ).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(
                rusqlite::params![school_id, academic_year_id, class_id, tid],
                |row| {
                    Ok(RecapSubjectColumn {
                        class_subject_id: row.get(0)?,
                        subject_name: row.get(1)?,
                        subject_code: row.get(2)?,
                        coefficient: row.get(3)?,
                    })
                },
            )
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    } else {
        let mut stmt = conn
            .prepare(
                "SELECT cs.id, s.name, s.code, cs.coefficient
             FROM class_subjects cs JOIN subjects s ON cs.subject_id = s.id
             WHERE cs.school_id=?1 AND cs.academic_year_id=?2 AND cs.class_id=?3
             ORDER BY s.name",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(
                rusqlite::params![school_id, academic_year_id, class_id],
                |row| {
                    Ok(RecapSubjectColumn {
                        class_subject_id: row.get(0)?,
                        subject_name: row.get(1)?,
                        subject_code: row.get(2)?,
                        coefficient: row.get(3)?,
                    })
                },
            )
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    };

    let allowed: std::collections::HashSet<String> = subjects
        .iter()
        .map(|s| s.class_subject_id.clone())
        .collect();

    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.student_id, s.first_name, s.last_name, s.matricule
         FROM enrollments e JOIN students s ON e.student_id = s.id
         WHERE e.class_id=?1 AND e.academic_year_id=?2 AND e.status='ACTIVE' AND e.school_id=?3
         ORDER BY s.last_name, s.first_name",
        )
        .map_err(|e| e.to_string())?;
    let students_raw: Vec<(String, String, String, String, Option<String>)> = stmt
        .query_map(
            rusqlite::params![class_id, academic_year_id, school_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let evaluable = grade_evaluable_sql("g");
    let sql = format!(
        "SELECT g.enrollment_id, g.class_subject_id, g.score, g.max_score, g.is_absent
         FROM grades g
         JOIN class_subjects cs ON g.class_subject_id = cs.id
         WHERE g.school_id=?1 AND g.academic_year_id=?2 AND g.grading_period_id=?3
           AND cs.class_id=?4 AND cs.school_id=?1 AND cs.academic_year_id=?2
           AND {evaluable}"
    );
    let mut acc: std::collections::HashMap<(String, String), (f64, f64)> =
        std::collections::HashMap::new();
    {
        let mut g_stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let rows = g_stmt
            .query_map(
                rusqlite::params![school_id, academic_year_id, grading_period_id, class_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, f64>(2)?,
                        row.get::<_, f64>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .map_err(|e| e.to_string())?;
        for (eid, csid, score, max_score, is_absent) in rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
        {
            if !allowed.contains(&csid) {
                continue;
            }
            let on20 = if is_absent != 0 {
                0.0
            } else {
                score / max_score * 20.0
            };
            let entry = acc.entry((eid, csid)).or_insert((0.0, 0.0));
            entry.0 += on20;
            entry.1 += 1.0;
        }
    }

    let mut rows_out: Vec<RecapStudentRow> = Vec::new();
    for (en_id, student_id, first_name, last_name, matricule) in students_raw {
        let mut averages: std::collections::HashMap<String, Option<f64>> =
            std::collections::HashMap::new();
        let mut weighted_sum = 0.0_f64;
        let mut coeff_sum = 0.0_f64;
        for s in &subjects {
            let avg = acc
                .get(&(en_id.clone(), s.class_subject_id.clone()))
                .map(|(sum, count)| if *count > 0.0 { sum / count } else { 0.0 });
            if let Some(a) = avg {
                weighted_sum += a * s.coefficient;
                coeff_sum += s.coefficient;
            }
            averages.insert(s.class_subject_id.clone(), avg);
        }
        let general_average = if coeff_sum > 0.0 {
            Some(weighted_sum / coeff_sum)
        } else {
            None
        };
        rows_out.push(RecapStudentRow {
            enrollment_id: en_id,
            student_id,
            first_name,
            last_name,
            matricule,
            averages,
            general_average,
            rank: 0,
        });
    }

    let averages: Vec<Option<f64>> = rows_out.iter().map(|r| r.general_average).collect();
    for (row, rank) in rows_out.iter_mut().zip(competition_ranks(&averages)) {
        row.rank = rank;
    }

    Ok(ClassNotesRecap {
        subjects,
        students: rows_out,
    })
}

#[tauri::command]
pub fn get_class_notes_recap(
    school_id: String,
    academic_year_id: String,
    class_id: String,
    grading_period_id: String,
    teacher_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<ClassNotesRecap, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let sess = crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "PROFESSEUR"])?;
    let teacher_id =
        scoped_pedagogical_teacher_id(&conn, &sess, &school_id, teacher_id.as_deref())?;
    get_class_notes_recap_conn(
        &conn,
        &school_id,
        &academic_year_id,
        &class_id,
        &grading_period_id,
        teacher_id.as_deref(),
    )
}

// ── TEACHER ASSIGNMENTS ──────────────────────────────────────

fn get_teacher_assignments_conn(
    conn: &Connection,
    school_id: &str,
    academic_year_id: &str,
    teacher_id: &str,
) -> Result<Vec<crate::models::TeacherAssignment>, String> {
    let mut stmt = conn.prepare(
         "SELECT ta.id, ta.school_id, ta.academic_year_id, ta.teacher_id, ta.class_subject_id,
                 COALESCE(NULLIF(p.first_name || ' ' || p.last_name, ' '), stf.nom || ' ' || stf.prenoms),
                 s.name, c.name
          FROM teacher_assignments ta
          JOIN class_subjects cs ON ta.class_subject_id = cs.id
          JOIN subjects s ON cs.subject_id = s.id
          JOIN classes c ON cs.class_id = c.id
          LEFT JOIN profiles p ON p.user_id = ta.teacher_id AND p.school_id = ta.school_id
          LEFT JOIN staff stf ON stf.id = p.staff_id AND stf.school_id = ta.school_id
          WHERE ta.school_id=?1 AND ta.academic_year_id=?2 AND (ta.teacher_id=?3 OR stf.id=?3)
          ORDER BY c.name, s.name"
    ).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(
            rusqlite::params![school_id, academic_year_id, teacher_id],
            |row| {
                Ok(crate::models::TeacherAssignment {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    academic_year_id: row.get(2)?,
                    teacher_id: row.get(3)?,
                    class_subject_id: row.get(4)?,
                    teacher_name: row.get(5)?,
                    subject_name: row.get(6)?,
                    class_name: row.get(7)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for r in rows {
        if let Ok(ta) = r {
            res.push(ta);
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn get_teacher_assignments(
    school_id: String,
    academic_year_id: String,
    teacher_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::TeacherAssignment>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let sess = crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let teacher_id = scoped_pedagogical_teacher_id(&conn, &sess, &school_id, Some(&teacher_id))?
        .ok_or_else(|| {
            "Accès refusé : aucune fiche professeur n'est liée à ce compte.".to_string()
        })?;
    get_teacher_assignments_conn(&conn, &school_id, &academic_year_id, &teacher_id)
}

#[tauri::command]
pub fn assign_teacher_to_class_subject(
    school_id: String,
    academic_year_id: String,
    teacher_id: String,
    class_subject_id: String,
    state: State<'_, DbState>,
) -> Result<crate::models::TeacherAssignment, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO teacher_assignments (id, school_id, academic_year_id, teacher_id, class_subject_id, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?6)",
        rusqlite::params![id, school_id, academic_year_id, teacher_id, class_subject_id, now]
    ).map_err(|e| format!("Erreur SQL: {}", e))?;
    enqueue_entity(&conn, "teacher_assignments", &school_id, &id);
    Ok(crate::models::TeacherAssignment {
        id,
        school_id,
        academic_year_id,
        teacher_id,
        class_subject_id,
        teacher_name: None,
        subject_name: None,
        class_name: None,
    })
}

// ── STRUCTURE PÉDAGOGIQUE (Sections → Niveaux → Séries) ──────

#[tauri::command(async)]
pub fn get_sections(
    school_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::Section>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let mut stmt = conn
        .prepare("SELECT id, school_id, name FROM sections WHERE school_id = ? ORDER BY name")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([school_id], |row| {
            Ok(crate::models::Section {
                id: row.get(0)?,
                school_id: row.get(1)?,
                name: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for r in rows {
        if let Ok(s) = r {
            res.push(s);
        }
    }
    Ok(res)
}

#[tauri::command]
pub fn create_section(
    school_id: String,
    name: String,
    state: State<'_, DbState>,
) -> Result<crate::models::Section, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO sections (id, school_id, name, created_at, updated_at) VALUES (?1,?2,?3,?4,?4)",
        rusqlite::params![id, school_id, name, now]
    ).map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "sections", &school_id, &id);
    Ok(crate::models::Section {
        id,
        school_id,
        name,
    })
}

#[tauri::command]
pub fn update_section(
    id: String,
    school_id: String,
    name: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE sections SET name = ?1, updated_at = ?2 WHERE id = ?3 AND school_id = ?4",
        rusqlite::params![name, now, id, school_id],
    )
    .map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "sections", &school_id, &id);
    Ok(())
}

#[tauri::command]
pub fn delete_section(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    conn.execute(
        "DELETE FROM sections WHERE id = ?1 AND school_id = ?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "sections", &school_id, &id);
    Ok(())
}

#[tauri::command(async)]
pub fn get_levels(
    school_id: String,
    section_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::Level>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let mut levels = Vec::new();
    if let Some(sid) = section_id {
        let mut stmt = conn.prepare("SELECT id, school_id, section_id, name, level_order FROM levels WHERE school_id = ? AND section_id = ? ORDER BY level_order").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([school_id, sid], |row| {
                Ok(crate::models::Level {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    section_id: row.get(2)?,
                    name: row.get(3)?,
                    level_order: row.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            levels.push(row.map_err(|e| e.to_string())?);
        }
    } else {
        let mut stmt = conn.prepare("SELECT id, school_id, section_id, name, level_order FROM levels WHERE school_id = ? ORDER BY level_order").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([school_id], |row| {
                Ok(crate::models::Level {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    section_id: row.get(2)?,
                    name: row.get(3)?,
                    level_order: row.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            levels.push(row.map_err(|e| e.to_string())?);
        }
    }
    Ok(levels)
}

#[tauri::command]
pub fn create_level(
    school_id: String,
    section_id: String,
    name: String,
    level_order: i64,
    state: State<'_, DbState>,
) -> Result<crate::models::Level, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO levels (id, school_id, section_id, name, level_order, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
        rusqlite::params![id, school_id, section_id, name, level_order, now]
    ).map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "levels", &school_id, &id);
    Ok(crate::models::Level {
        id,
        school_id,
        section_id,
        name,
        level_order,
    })
}

#[tauri::command]
pub fn update_level(
    id: String,
    school_id: String,
    name: String,
    level_order: i64,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE levels SET name = ?1, level_order = ?2, updated_at = ?3 WHERE id = ?4 AND school_id = ?5",
        rusqlite::params![name, level_order, now, id, school_id]
    ).map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "levels", &school_id, &id);
    Ok(())
}

#[tauri::command]
pub fn delete_level(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    conn.execute(
        "DELETE FROM levels WHERE id = ?1 AND school_id = ?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "levels", &school_id, &id);
    Ok(())
}

#[tauri::command]
pub fn get_series(
    school_id: String,
    level_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::Series>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let mut series = Vec::new();
    if let Some(lid) = level_id {
        let mut stmt = conn.prepare("SELECT id, school_id, level_id, name FROM series WHERE school_id = ? AND level_id = ?").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([school_id, lid], |row| {
                Ok(crate::models::Series {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    level_id: row.get(2)?,
                    name: row.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            series.push(row.map_err(|e| e.to_string())?);
        }
    } else {
        let mut stmt = conn
            .prepare("SELECT id, school_id, level_id, name FROM series WHERE school_id = ?")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([school_id], |row| {
                Ok(crate::models::Series {
                    id: row.get(0)?,
                    school_id: row.get(1)?,
                    level_id: row.get(2)?,
                    name: row.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            series.push(row.map_err(|e| e.to_string())?);
        }
    }
    Ok(series)
}

#[tauri::command]
pub fn create_series(
    school_id: String,
    level_id: String,
    name: String,
    state: State<'_, DbState>,
) -> Result<crate::models::Series, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO series (id, school_id, level_id, name, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
        rusqlite::params![id, school_id, level_id, name, now]
    ).map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "series", &school_id, &id);
    Ok(crate::models::Series {
        id,
        school_id,
        level_id,
        name,
    })
}

#[tauri::command]
pub fn update_series(
    id: String,
    school_id: String,
    name: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE series SET name = ?1, updated_at = ?2 WHERE id = ?3 AND school_id = ?4",
        rusqlite::params![name, now, id, school_id],
    )
    .map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "series", &school_id, &id);
    Ok(())
}

#[tauri::command]
pub fn delete_series(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    conn.execute(
        "DELETE FROM series WHERE id = ?1 AND school_id = ?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "series", &school_id, &id);
    Ok(())
}

// ── MODULE PERSONNEL ──────────────────────────────────────────────────────────

fn row_to_staff(row: &rusqlite::Row<'_>) -> rusqlite::Result<crate::models::Staff> {
    Ok(crate::models::Staff {
        id: row.get(0)?,
        school_id: row.get(1)?,
        matricule: row.get(2)?,
        nom: row.get(3)?,
        prenoms: row.get(4)?,
        sexe: row.get(5)?,
        date_naissance: row.get(6)?,
        lieu_naissance: row.get(7)?,
        nationalite: row.get(8)?,
        photo_url: row.get(9)?,
        situation_matrimoniale: row.get(10)?,
        nombre_enfants: row.get(11)?,
        telephone_principal: row.get(12)?,
        telephone_secondaire: row.get(13)?,
        email: row.get(14)?,
        adresse: row.get(15)?,
        region: row.get(16)?,
        prefecture: row.get(17)?,
        commune: row.get(18)?,
        quartier: row.get(19)?,
        urgence_nom: row.get(20)?,
        urgence_telephone: row.get(21)?,
        type_personnel: row.get(22)?,
        fonction: row.get(23)?,
        statut_professionnel: row.get(24)?,
        matricule_professionnel: row.get(25)?,
        categorie: row.get(26)?,
        grade: row.get(27)?,
        classe_grade: row.get(28)?,
        echelon: row.get(29)?,
        indice: row.get(30)?,
        diplome_academique: row.get(31)?,
        diplome_professionnel: row.get(32)?,
        specialite: row.get(33)?,
        date_recrutement: row.get(34)?,
        date_entree_fonction_pub: row.get(35)?,
        etablissement: row.get(36)?,
        annee_scolaire_id: row.get(37)?,
        fonction_etablissement: row.get(38)?,
        decision_affectation_num: row.get(39)?,
        date_affectation: row.get(40)?,
        date_prise_service: row.get(41)?,
        date_arrivee_region: row.get(42)?,
        date_arrivee_etablissement: row.get(43)?,
        ancien_etablissement: row.get(44)?,
        service_direction: row.get(45)?,
        matiere_principale: row.get(46)?,
        matieres_secondaires: row.get(47)?,
        classes_principales: row.get(48)?,
        volume_horaire_hebdo: row.get(49)?,
        est_prof_principal: row.get::<_, i64>(50)? != 0,
        est_responsable_classe: row.get::<_, i64>(51)? != 0,
        heures_prevues: row.get(52)?,
        heures_effectuees: row.get(53)?,
        statut_administratif: row.get(54)?,
        date_debut_conge: row.get(55)?,
        date_fin_conge: row.get(56)?,
        date_disponibilite: row.get(57)?,
        date_mutation: row.get(58)?,
        date_suspension: row.get(59)?,
        date_retraite: row.get(60)?,
        date_depart: row.get(61)?,
        motif_depart: row.get(62)?,
        observations: row.get(63)?,
        est_actif: row.get::<_, i64>(64)? != 0,
        created_by: row.get(65)?,
        updated_by: row.get(66)?,
        created_at: row.get(67)?,
        updated_at: row.get(68)?,
    })
}

const STAFF_SELECT: &str = "
    SELECT staff.id, staff.school_id,
        staff.matricule, staff.nom, staff.prenoms, staff.sexe, staff.date_naissance, staff.lieu_naissance,
        staff.nationalite, staff.photo_url, staff.situation_matrimoniale, staff.nombre_enfants,
        staff.telephone_principal, staff.telephone_secondaire, staff.email, staff.adresse,
        staff.region, staff.prefecture, staff.commune, staff.quartier, staff.urgence_nom, staff.urgence_telephone,
        staff.type_personnel, staff.fonction, staff.statut_professionnel, staff.matricule_professionnel,
        staff.categorie, staff.grade, staff.classe_grade, staff.echelon, staff.indice,
        staff.diplome_academique, staff.diplome_professionnel, staff.specialite,
        staff.date_recrutement, staff.date_entree_fonction_pub,
        staff.etablissement, staff.annee_scolaire_id, staff.fonction_etablissement,
        staff.decision_affectation_num, staff.date_affectation, staff.date_prise_service,
        staff.date_arrivee_region, staff.date_arrivee_etablissement, staff.ancien_etablissement, staff.service_direction,
        staff.matiere_principale, staff.matieres_secondaires, 
        (SELECT GROUP_CONCAT(DISTINCT c.name) FROM class_subjects cs JOIN classes c ON cs.class_id = c.id WHERE cs.teacher_id = staff.id AND cs.school_id = staff.school_id) as classes_principales,
        staff.volume_horaire_hebdo, staff.est_prof_principal, staff.est_responsable_classe,
        staff.heures_prevues, staff.heures_effectuees,
        staff.statut_administratif, staff.date_debut_conge, staff.date_fin_conge, staff.date_disponibilite,
        staff.date_mutation, staff.date_suspension, staff.date_retraite, staff.date_depart, staff.motif_depart, staff.observations,
        staff.est_actif, staff.created_by, staff.updated_by, staff.created_at, staff.updated_at
    FROM staff";

/// Liste tout le personnel d'un établissement.
/// `include_photos = false` écarte les photos en base64 (plusieurs Mo) quand l'appelant
/// ne les affiche pas — c'est le cas des Archives.
#[tauri::command(async)]
pub fn get_staff(
    school_id: String,
    include_photos: Option<bool>,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::Staff>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
    )?;
    let select_clause = if include_photos == Some(false) {
        STAFF_SELECT.replace("staff.photo_url,", "CAST(NULL AS TEXT) as photo_url,")
    } else {
        STAFF_SELECT.to_string()
    };
    let query = format!("{} WHERE school_id=?1 ORDER BY nom, prenoms", select_clause);
    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![school_id], row_to_staff)
        .map_err(|e| e.to_string())?;
    let mut res = Vec::new();
    for r in rows {
        match r {
            Ok(s) => res.push(s),
            Err(e) => return Err(format!("Erreur lecture personnel: {:?}", e)),
        }
    }
    Ok(res)
}

/// Photo d'un seul membre du personnel, chargée à la demande (fiche d'édition).
#[tauri::command(async)]
pub fn get_staff_photo(
    staff_id: String,
    state: State<'_, DbState>,
) -> Result<Option<String>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let school_id: String = conn
        .query_row(
            "SELECT school_id FROM staff WHERE id = ?1",
            rusqlite::params![staff_id],
            |row| row.get(0),
        )
        .map_err(|_| "Membre du personnel introuvable.".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
    )?;

    conn.query_row(
        "SELECT photo_url FROM staff WHERE id = ?1",
        rusqlite::params![staff_id],
        |row| row.get::<_, Option<String>>(0),
    )
    .map_err(|e| format!("Erreur lecture photo du personnel: {}", e))
}

/// Crée un nouveau membre du personnel
#[tauri::command]
pub fn create_staff(
    school_id: String,
    nom: String,
    prenoms: String,
    sexe: Option<String>,
    matricule: Option<String>,
    type_personnel: Option<String>,
    fonction: Option<String>,
    statut_administratif: Option<String>,
    state: State<'_, DbState>,
) -> Result<crate::models::Staff, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let statut = statut_administratif.unwrap_or_else(|| "Actif".to_string());
    conn.execute(
        "INSERT INTO staff (id, school_id, nom, prenoms, sexe, matricule, type_personnel, fonction, statut_administratif, est_actif, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,1,?10,?10)",
        rusqlite::params![id, school_id, nom, prenoms, sexe, matricule, type_personnel, fonction, statut, now]
    ).map_err(|e| format!("Erreur SQL: {}", e))?;
    enqueue_entity(&conn, "staff", &school_id, &id);
    let query = format!("{} WHERE id=?1", STAFF_SELECT);
    let staff = conn
        .query_row(&query, rusqlite::params![id], row_to_staff)
        .map_err(|e| e.to_string())?;
    Ok(staff)
}

/// Met à jour toutes les informations d'un membre du personnel
#[tauri::command]
pub fn update_staff(staff: crate::models::Staff, state: State<'_, DbState>) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &staff.school_id, &["DIRECTION", "SECRETAIRE"])?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE staff SET
            matricule=?1, nom=?2, prenoms=?3, sexe=?4, date_naissance=?5, lieu_naissance=?6,
            nationalite=?7, photo_url=?8, situation_matrimoniale=?9, nombre_enfants=?10,
            telephone_principal=?11, telephone_secondaire=?12, email=?13, adresse=?14,
            region=?15, prefecture=?16, commune=?17, quartier=?18,
            urgence_nom=?19, urgence_telephone=?20,
            type_personnel=?21, fonction=?22, statut_professionnel=?23,
            matricule_professionnel=?24, categorie=?25, grade=?26, classe_grade=?27,
            echelon=?28, indice=?29, diplome_academique=?30, diplome_professionnel=?31,
            specialite=?32, date_recrutement=?33, date_entree_fonction_pub=?34,
            etablissement=?35, annee_scolaire_id=?36, fonction_etablissement=?37,
            decision_affectation_num=?38, date_affectation=?39, date_prise_service=?40,
            date_arrivee_region=?41, date_arrivee_etablissement=?42,
            ancien_etablissement=?43, service_direction=?44,
            matiere_principale=?45, matieres_secondaires=?46, classes_principales=?47,
            volume_horaire_hebdo=?48, est_prof_principal=?49, est_responsable_classe=?50,
            heures_prevues=?51, heures_effectuees=?52,
            statut_administratif=?53, date_debut_conge=?54, date_fin_conge=?55,
            date_disponibilite=?56, date_mutation=?57, date_suspension=?58,
            date_retraite=?59, date_depart=?60, motif_depart=?61, observations=?62,
            est_actif=?63, updated_by=?64, updated_at=?65
         WHERE id=?66 AND school_id=?67",
        rusqlite::params![
            staff.matricule,
            staff.nom,
            staff.prenoms,
            staff.sexe,
            staff.date_naissance,
            staff.lieu_naissance,
            staff.nationalite,
            staff.photo_url,
            staff.situation_matrimoniale,
            staff.nombre_enfants,
            staff.telephone_principal,
            staff.telephone_secondaire,
            staff.email,
            staff.adresse,
            staff.region,
            staff.prefecture,
            staff.commune,
            staff.quartier,
            staff.urgence_nom,
            staff.urgence_telephone,
            staff.type_personnel,
            staff.fonction,
            staff.statut_professionnel,
            staff.matricule_professionnel,
            staff.categorie,
            staff.grade,
            staff.classe_grade,
            staff.echelon,
            staff.indice,
            staff.diplome_academique,
            staff.diplome_professionnel,
            staff.specialite,
            staff.date_recrutement,
            staff.date_entree_fonction_pub,
            staff.etablissement,
            staff.annee_scolaire_id,
            staff.fonction_etablissement,
            staff.decision_affectation_num,
            staff.date_affectation,
            staff.date_prise_service,
            staff.date_arrivee_region,
            staff.date_arrivee_etablissement,
            staff.ancien_etablissement,
            staff.service_direction,
            staff.matiere_principale,
            staff.matieres_secondaires,
            staff.classes_principales,
            staff.volume_horaire_hebdo,
            if staff.est_prof_principal { 1i64 } else { 0i64 },
            if staff.est_responsable_classe {
                1i64
            } else {
                0i64
            },
            staff.heures_prevues,
            staff.heures_effectuees,
            staff.statut_administratif,
            staff.date_debut_conge,
            staff.date_fin_conge,
            staff.date_disponibilite,
            staff.date_mutation,
            staff.date_suspension,
            staff.date_retraite,
            staff.date_depart,
            staff.motif_depart,
            staff.observations,
            if staff.est_actif { 1i64 } else { 0i64 },
            staff.updated_by,
            now,
            staff.id,
            staff.school_id
        ],
    )
    .map_err(|e| format!("Erreur SQL update_staff: {}", e))?;
    enqueue_entity(&conn, "staff", &staff.school_id, &staff.id);
    Ok(())
}

/// Supprime un membre du personnel
#[tauri::command]
pub fn delete_staff(
    id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    conn.execute(
        "DELETE FROM staff WHERE id=?1 AND school_id=?2",
        rusqlite::params![id, school_id],
    )
    .map_err(|e| e.to_string())?;

    // Enregistrer la mutation DELETE pour la sync Supabase
    let payload = serde_json::json!({ "id": id });
    let mutation_id = uuid::Uuid::new_v4().to_string();
    let _ = conn.execute(
        "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status) VALUES (?1, ?2, 'staff', ?3, 'DELETE', ?4, 'PENDING')",
        rusqlite::params![mutation_id, school_id, id, payload.to_string()],
    );

    Ok(())
}

/// Met à jour la colonne `classes_principales` du staff en fonction de ses affectations de cours
#[tauri::command]
pub fn update_staff_classes(
    staff_id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;

    let mut stmt = conn
        .prepare(
            "
        SELECT DISTINCT c.name 
        FROM class_subjects cs
        JOIN classes c ON cs.class_id = c.id
        WHERE cs.teacher_id = ?1 AND cs.school_id = ?2
        ORDER BY c.name ASC
    ",
        )
        .map_err(|e| e.to_string())?;

    let class_iter = stmt
        .query_map(rusqlite::params![staff_id, school_id], |row| {
            row.get::<_, String>(0)
        })
        .map_err(|e| e.to_string())?;

    let mut classes: Vec<String> = Vec::new();
    for name in class_iter {
        if let Ok(n) = name {
            classes.push(n);
        }
    }

    let classes_str = if classes.is_empty() {
        None
    } else {
        Some(classes.join(", "))
    };

    let now = chrono::Utc::now().to_rfc3339();

    conn.execute(
        "UPDATE staff SET classes_principales=?1, updated_at=?2 WHERE id=?3 AND school_id=?4",
        rusqlite::params![classes_str, now, staff_id, school_id],
    )
    .map_err(|e| e.to_string())?;

    enqueue_entity(&conn, "staff", &school_id, &staff_id);
    Ok(())
}

// ══════════════════════════════════════════════════════════════════════════════
// Emploi du temps
// ══════════════════════════════════════════════════════════════════════════════

#[derive(Serialize, Deserialize, Clone)]
pub struct TimetableSlot {
    pub id: String,
    pub class_id: String,
    pub day_of_week: i64,
    pub slot_index: i64,
    pub subject_id: Option<String>,
    pub subject_code: Option<String>,
    pub subject_name: Option<String>,
}

#[tauri::command]
pub fn get_timetable(
    school_id: String,
    academic_year_id: String,
    class_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<TimetableSlot>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let mut stmt = conn
        .prepare(
            "SELECT t.id, t.class_id, t.day_of_week, t.slot_index, t.subject_id,
                s.code, s.name
         FROM timetable_slots t
         LEFT JOIN subjects s ON s.id = t.subject_id
         WHERE t.school_id=?1 AND t.academic_year_id=?2 AND t.class_id=?3
         ORDER BY t.day_of_week, t.slot_index",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(
            rusqlite::params![school_id, academic_year_id, class_id],
            |row| {
                Ok(TimetableSlot {
                    id: row.get(0)?,
                    class_id: row.get(1)?,
                    day_of_week: row.get(2)?,
                    slot_index: row.get(3)?,
                    subject_id: row.get(4)?,
                    subject_code: row.get(5)?,
                    subject_name: row.get(6)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;

    rows.map(|r| r.map_err(|e| e.to_string())).collect()
}

#[tauri::command]
pub fn save_timetable_slot(
    school_id: String,
    academic_year_id: String,
    class_id: String,
    day_of_week: i64,
    slot_index: i64,
    subject_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SECRETAIRE"])?;
    ensure_year_is_open(&conn, &school_id, &academic_year_id)?;
    let now = chrono::Utc::now().to_rfc3339();
    let id = uuid::Uuid::new_v4().to_string();

    conn.execute(
        "INSERT INTO timetable_slots (id, school_id, academic_year_id, class_id, day_of_week, slot_index, subject_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
         ON CONFLICT(academic_year_id, class_id, day_of_week, slot_index)
         DO UPDATE SET subject_id=excluded.subject_id, updated_at=excluded.updated_at",
        rusqlite::params![id, school_id, academic_year_id, class_id, day_of_week, slot_index, subject_id, now],
    ).map_err(|e| e.to_string())?;

    // Récupérer l'ID réellement persisté (en cas de conflit sur le créneau, l'ancien ID est conservé)
    let persisted_id: String = conn
        .query_row(
            "SELECT id FROM timetable_slots WHERE academic_year_id=?1 AND class_id=?2 AND day_of_week=?3 AND slot_index=?4",
            rusqlite::params![academic_year_id, class_id, day_of_week, slot_index],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    enqueue_entity(&conn, "timetable_slots", &school_id, &persisted_id);

    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : Offline Auth
// ──────────────────────────────────────────────
use bcrypt::{hash, DEFAULT_COST};

#[tauri::command]
pub async fn store_offline_credentials(
    token: String,
    password: String,
    state: tauri::State<'_, DbState>,
) -> Result<(), String> {
    if password.chars().count() < 6 {
        return Err("Le mot de passe doit contenir au moins 6 caractères.".to_string());
    }

    let (supabase_url, supabase_anon_key) = crate::sync::get_supabase_config()?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Client HTTP : {}", e))?;
    let auth_user = crate::auth_guard::verify_supabase_user_token(
        &supabase_url,
        &supabase_anon_key,
        &token,
        &client,
    )
    .await?;
    let email = auth_user
        .email
        .ok_or_else(|| "Compte sans adresse e-mail.".to_string())?;
    let password_hash = hash(&password, DEFAULT_COST).map_err(|e| format!("Erreur hash: {}", e))?;

    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let updated = conn
        .execute(
            "UPDATE users SET password_hash = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
            rusqlite::params![password_hash, auth_user.id],
        )
        .map_err(|e| e.to_string())?;
    if updated == 0 {
        conn.execute(
            "INSERT INTO users (id, email, username, password_hash, status) VALUES (?1, ?2, ?2, ?3, 'ACTIVE')",
            rusqlite::params![auth_user.id, email, password_hash],
        ).map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Supprime complètement une école et toutes ses données du SQLite local.
/// Appelé quand le SUPER_ADMIN supprime un établissement depuis Supabase,
/// pour que le SQLite de cette machine soit cohérent immédiatement.
pub const PURGE_TABLES_WHITELIST: &[&str] = &[
    "library_penalties",
    "library_loans",
    "library_reservations",
    "library_copies",
    "library_readers",
    "library_books",
    "library_categories",
    "library_settings",
    "grades",
    "teacher_assignments",
    "class_subjects",
    "grading_periods",
    "grade_types",
    "subjects",
    "payments",
    "fee_structures",
    "enrollment_history",
    "enrollments",
    "timetable_slots",
    "classes",
    "students",
    "academic_years",
    "staff",
    "pending_mutations",
    "sync_inbox",
    "audit_logs",
    "devices",
    "licenses",
    "user_roles",
    "profiles",
    "schools",
];

/// Valide le format strict de l'identifiant d'école (alphanumérique, tirets, underscores).
pub fn validate_school_id(school_id: &str) -> Result<&str, String> {
    let trimmed = school_id.trim();
    if trimmed.is_empty() {
        return Err("L'identifiant d'établissement ne peut pas être vide.".to_string());
    }
    if trimmed.len() > 64 {
        return Err(
            "L'identifiant d'établissement est trop long (maximum 64 caractères).".to_string(),
        );
    }
    let is_valid = trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !is_valid {
        return Err(format!(
            "Format d'identifiant d'établissement invalide : caractères interdits détectés dans '{}'.",
            trimmed
        ));
    }
    Ok(trimmed)
}

/// Supprime de façon atomique (transactionnelle) et paramétrée toutes les données d'une école.
pub fn purge_school_data(conn: &mut rusqlite::Connection, school_id: &str) -> Result<(), String> {
    let valid_school_id = validate_school_id(school_id)?;

    let tx = conn
        .transaction()
        .map_err(|e| format!("Erreur ouverture transaction: {}", e))?;

    // 1. Module Bibliothèque (si tables présentes)
    let library_tables = [
        "library_penalties",
        "library_loans",
        "library_reservations",
        "library_copies",
        "library_readers",
        "library_books",
        "library_categories",
        "library_settings",
    ];
    for table in &library_tables {
        if PURGE_TABLES_WHITELIST.contains(table) {
            let sql = format!("DELETE FROM {} WHERE school_id = ?1", table);
            let _ = tx.execute(&sql, rusqlite::params![valid_school_id]);
        }
    }

    // 2. Module Pédagogique & Notes
    for table in &[
        "grades",
        "teacher_assignments",
        "class_subjects",
        "grading_periods",
        "grade_types",
        "subjects",
    ] {
        if PURGE_TABLES_WHITELIST.contains(table) {
            let sql = format!("DELETE FROM {} WHERE school_id = ?1", table);
            let _ = tx.execute(&sql, rusqlite::params![valid_school_id]);
        }
    }

    // 3. Module Financier
    for table in &["payments", "fee_structures"] {
        if PURGE_TABLES_WHITELIST.contains(table) {
            let sql = format!("DELETE FROM {} WHERE school_id = ?1", table);
            let _ = tx.execute(&sql, rusqlite::params![valid_school_id]);
        }
    }

    // 4. Inscriptions & Élèves
    // enrollment_history pointe vers enrollments.id (pas de colonne school_id directe)
    let _ = tx.execute(
        "DELETE FROM enrollment_history WHERE enrollment_id IN (SELECT id FROM enrollments WHERE school_id = ?1)",
        rusqlite::params![valid_school_id],
    );
    for table in &[
        "enrollments",
        "timetable_slots",
        "classes",
        "students",
        "academic_years",
        "staff",
    ] {
        if PURGE_TABLES_WHITELIST.contains(table) {
            let sql = format!("DELETE FROM {} WHERE school_id = ?1", table);
            let _ = tx.execute(&sql, rusqlite::params![valid_school_id]);
        }
    }

    // 5. Synchronisation, Devices, Licences
    for table in &[
        "pending_mutations",
        "sync_inbox",
        "audit_logs",
        "devices",
        "licenses",
    ] {
        if PURGE_TABLES_WHITELIST.contains(table) {
            let sql = format!("DELETE FROM {} WHERE school_id = ?1", table);
            let _ = tx.execute(&sql, rusqlite::params![valid_school_id]);
        }
    }

    // 6. Utilisateurs exclusifs à cette école (qui n'appartiennent à aucune autre école et ne sont pas SUPER_ADMIN)
    let _ = tx.execute(
        "DELETE FROM users WHERE id IN (
            SELECT ur.user_id FROM user_roles ur WHERE ur.school_id = ?1
        ) AND id NOT IN (
            SELECT ur2.user_id FROM user_roles ur2 WHERE ur2.school_id <> ?1
        ) AND id NOT IN (
            SELECT ur3.user_id FROM user_roles ur3
            JOIN roles r ON r.id = ur3.role_id
            WHERE r.name = 'SUPER_ADMIN'
        )",
        rusqlite::params![valid_school_id],
    );

    // 7. Rôles et profils de l'école
    let _ = tx.execute(
        "DELETE FROM user_roles WHERE school_id = ?1",
        rusqlite::params![valid_school_id],
    );
    let _ = tx.execute(
        "DELETE FROM profiles WHERE school_id = ?1",
        rusqlite::params![valid_school_id],
    );
    let _ = tx.execute(
        "DELETE FROM local_session_tokens WHERE school_id = ?1",
        rusqlite::params![valid_school_id],
    );

    // 8. École elle-même
    tx.execute(
        "DELETE FROM schools WHERE id = ?1",
        rusqlite::params![valid_school_id],
    )
    .map_err(|e| format!("Erreur suppression école: {}", e))?;

    tx.commit()
        .map_err(|e| format!("Erreur validation transaction purge: {}", e))?;

    Ok(())
}

/// Supprime complètement une école et toutes ses données du SQLite local.
/// (ORI-SEC-004) : Exécution sécurisée avec paramètres bindés rusqlite, validation
/// du format de school_id et atomicité via transaction (rollback automatique en cas d'erreur).
#[tauri::command]
pub fn purge_local_school(
    school_id: String,
    state: tauri::State<'_, DbState>,
) -> Result<(), String> {
    let mut conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;

    // (ORI-SEC-003) : Seul le Super Administrateur peut déclencher la purge locale
    crate::auth_guard::require_super_admin(&conn)?;

    // (ORI-SEC-004) : Purge transactionnelle sécurisée
    purge_school_data(&mut conn, &school_id)
}

/// Vérifie si une école existe encore dans la base SQLite locale.
/// Utilisé au démarrage pour invalider une session hors-ligne dont l'école a été supprimée.
#[tauri::command]
pub fn check_local_school_exists(
    school_id: String,
    state: tauri::State<'_, DbState>,
) -> Result<bool, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM schools WHERE id = ?1",
            rusqlite::params![school_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(count > 0)
}

#[tauri::command]
pub fn login_offline(
    email: String,
    password: String,
    school_id: String,
    state: tauri::State<'_, DbState>,
) -> Result<LoginProfile, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    login_local_conn(&conn, &email, &password, &school_id)
}

// ── NOUVELLES COMMANDES POUR LE DASHBOARD DE SÉCURITÉ ──

#[derive(Serialize, Deserialize)]
pub struct DeviceRec {
    pub id: String,
    pub school_id: String,
    pub device_identifier: String,
    pub device_name: Option<String>,
    pub platform: Option<String>,
    pub status: String,
    pub last_seen_at: Option<String>,
}

#[tauri::command]
pub fn get_devices(school_id: String, state: State<'_, DbState>) -> Result<Vec<DeviceRec>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION"])?;
    let mut stmt = conn
        .prepare(
            "SELECT id, school_id, device_identifier, device_name, platform, status, last_seen_at 
         FROM devices WHERE school_id = ?1 ORDER BY last_seen_at DESC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(rusqlite::params![school_id], |row| {
            Ok(DeviceRec {
                id: row.get(0)?,
                school_id: row.get(1)?,
                device_identifier: row.get(2)?,
                device_name: row.get(3)?,
                platform: row.get(4)?,
                status: row.get(5)?,
                last_seen_at: row.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut devices = Vec::new();
    for r in rows {
        if let Ok(d) = r {
            devices.push(d);
        }
    }
    Ok(devices)
}

#[derive(Serialize, Deserialize)]
pub struct LicenseRec {
    pub id: String,
    pub school_id: String,
    pub license_key: String,
    pub status: String,
    pub starts_at: Option<String>,
    pub expires_at: Option<String>,
    pub max_devices: Option<i64>,
    #[serde(default)]
    pub is_current: bool,
}

#[tauri::command]
pub fn get_licenses(
    school_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<LicenseRec>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize_without_license_check(&conn, &school_id, &["DIRECTION"])?;
    let mut stmt = conn.prepare(
        "SELECT id, school_id, license_key, status, starts_at, expires_at, max_devices, is_current
         FROM licenses WHERE school_id = ?1 ORDER BY created_at DESC"
    ).map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(rusqlite::params![school_id], |row| {
            Ok(LicenseRec {
                id: row.get(0)?,
                school_id: row.get(1)?,
                license_key: row.get(2)?,
                status: row.get(3)?,
                starts_at: row.get(4)?,
                expires_at: row.get(5)?,
                max_devices: row.get(6)?,
                is_current: row.get::<_, i64>(7)? != 0,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut licenses = Vec::new();
    for r in rows {
        if let Ok(l) = r {
            licenses.push(l);
        }
    }
    Ok(licenses)
}

/// Validation pure d'un enregistrement avant persistance locale (UTC strict).
pub fn validate_license_record(
    license: &LicenseRec,
    session_school_id: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<(), String> {
    if license.school_id.trim().is_empty() || license.school_id != session_school_id {
        return Err("Licence non associée à l'établissement courant".to_string());
    }
    if !license.is_current {
        return Err("Une licence historique ne peut pas réautoriser l'accès".to_string());
    }
    if license.status != "ACTIVE" {
        return Err(format!(
            "Statut de licence non autorisé : {}",
            license.status
        ));
    }

    if let Some(ref starts) = license.starts_at {
        if !starts.trim().is_empty() {
            let start = parse_license_date(starts)?;
            if start > now {
                return Err("Licence pas encore active (date de début future)".to_string());
            }
        }
    }
    if let Some(ref expires) = license.expires_at {
        if !expires.trim().is_empty() {
            let expiry = parse_license_date(expires)?;
            if expiry <= now {
                return Err("Licence expirée".to_string());
            }
        }
    }
    Ok(())
}

fn normalized_license_date(value: Option<&str>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(crate) fn license_claims_match_record(
    claims: &LicenseClaims,
    license: &LicenseRec,
    session_school_id: &str,
) -> Result<(), String> {
    if claims.sub != license.id || claims.license_id != license.id {
        return Err("Le jeton ne correspond pas à cette licence".to_string());
    }
    if claims.school_id != session_school_id || license.school_id != session_school_id {
        return Err("Licence non associée à l'établissement courant".to_string());
    }
    if claims.license_key != license.license_key {
        return Err("Clé de licence différente de celle du jeton".to_string());
    }
    if claims.status != license.status {
        return Err("Statut de licence différent de celui du jeton".to_string());
    }
    if claims.is_current != license.is_current {
        return Err("Drapeau de licence différent de celui du jeton".to_string());
    }
    if license.max_devices.unwrap_or(claims.max_devices) != claims.max_devices {
        return Err("Quota d'appareils différent de celui du jeton".to_string());
    }
    if normalized_license_date(claims.starts_at.as_deref())
        != normalized_license_date(license.starts_at.as_deref())
    {
        return Err("Date de début différente de celle du jeton".to_string());
    }
    if normalized_license_date(claims.expires_at.as_deref())
        != normalized_license_date(license.expires_at.as_deref())
    {
        return Err("Date d'expiration différente de celle du jeton".to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn save_license(
    token: String,
    license: LicenseRec,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let mut conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    save_license_conn(&mut conn, &token, &license)
}

pub(crate) fn save_license_conn(
    conn: &mut Connection,
    token: &str,
    license: &LicenseRec,
) -> Result<(), String> {
    let session = crate::auth_guard::require_authenticated(conn)?;
    let device_identifier = current_device_identifier()?;
    let verified = verify_license_token_internal(
        token,
        &session.school_id,
        &device_identifier,
        &license_public_key_pem(),
    );
    if !verified.valid {
        return Err(format!(
            "Jeton de licence invalide : {}",
            verified
                .reason
                .unwrap_or_else(|| "raison inconnue".to_string())
        ));
    }
    let claims = verified
        .claims
        .ok_or_else(|| "Claims de licence absents".to_string())?;
    license_claims_match_record(&claims, license, &session.school_id)?;
    validate_license_record(license, &session.school_id, chrono::Utc::now())?;

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let existing_current: Option<i64> = tx
        .query_row(
            "SELECT is_current FROM licenses WHERE id = ?1",
            rusqlite::params![license.id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    match existing_current {
        Some(1) => {
            // Idempotence : la licence déjà courante est rafraîchie sans créer d'entrée.
            tx.execute(
                "UPDATE licenses
                 SET school_id = ?2, license_key = ?3, status = ?4, starts_at = ?5,
                     expires_at = ?6, max_devices = ?7, is_current = 1,
                     signed_token = ?8,
                     updated_at = CURRENT_TIMESTAMP
                 WHERE id = ?1",
                rusqlite::params![
                    license.id,
                    license.school_id,
                    license.license_key,
                    license.status,
                    license.starts_at,
                    license.expires_at,
                    license.max_devices,
                    token,
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        Some(_) => {
            return Err("Cette licence historique ne peut plus être activée.".to_string());
        }
        None => {
            // Archivage + promotion dans la même transaction : aucune fenêtre
            // où deux licences seraient courantes.
            tx.execute(
                "UPDATE licenses
                 SET is_current = 0,
                     status = CASE WHEN status = 'ACTIVE' THEN 'SUPERSEDED' ELSE status END,
                     signed_token = NULL,
                     updated_at = CURRENT_TIMESTAMP
                 WHERE school_id = ?1 AND is_current = 1",
                rusqlite::params![license.school_id],
            )
            .map_err(|e| e.to_string())?;

            tx.execute(
                "INSERT INTO licenses
                 (id, school_id, license_key, status, starts_at, expires_at, max_devices, is_current, signed_token, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, CURRENT_TIMESTAMP)",
                rusqlite::params![
                    license.id,
                    license.school_id,
                    license.license_key,
                    license.status,
                    license.starts_at,
                    license.expires_at,
                    license.max_devices,
                    token,
                ],
            ).map_err(|e| e.to_string())?;
        }
    }

    // [LIC-03] Maintenir la liaison locale de l'appareil courant lors d'un renouvellement
    // ou d'un changement de licence, sans supprimer l'historique des appareils.
    tx.execute(
        "UPDATE devices
         SET license_id = ?1,
             updated_at = CURRENT_TIMESTAMP
         WHERE school_id = ?2
           AND device_identifier = ?3
           AND status = 'ACTIVE'
           AND (deleted_at IS NULL OR deleted_at = 0)",
        rusqlite::params![license.id, license.school_id, device_identifier],
    )
    .map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_local_license(id: String, state: State<'_, DbState>) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::require_super_admin(&conn)?;
    // Archivage logique : l'historique n'est jamais supprimé.
    conn.execute(
        "UPDATE licenses
         SET is_current = 0,
             status = CASE WHEN status IN ('ACTIVE', 'SUPERSEDED') THEN 'REVOKED' ELSE status END,
             signed_token = NULL,
             updated_at = CURRENT_TIMESTAMP
         WHERE id = ?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn purge_local_licenses(school_id: String, state: State<'_, DbState>) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::require_super_admin(&conn)?;
    // Anciennement destructif : désormais purement un archivage de l'historique.
    conn.execute(
        "UPDATE licenses
         SET is_current = 0,
             status = CASE WHEN status = 'ACTIVE' THEN 'SUPERSEDED' ELSE status END,
             signed_token = NULL,
             updated_at = CURRENT_TIMESTAMP
         WHERE school_id = ?1",
        rusqlite::params![school_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDE : Vérification d'un token de licence hors ligne (LIC-01C)
// ──────────────────────────────────────────────
//
// Algorithme : RS256 (RSA avec SHA-256).
// Seule la clé publique RSA est intégrée au client Orion.
// La clé privée reste exclusivement conservée dans les secrets Supabase
// (ORION_LICENSE_PRIVATE_KEY_PEM).
// Aucune clé privée ni SUPABASE_JWT_SECRET n'est utilisée dans le client.

const EMBEDDED_LICENSE_PUBLIC_KEY: &str = include_str!("../license_public_key.pem");

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LicenseClaims {
    pub iss: String,
    pub sub: String, // license_id
    pub license_id: String,
    pub school_id: String,
    pub license_key: String,
    pub status: String,
    pub starts_at: Option<String>,
    pub expires_at: Option<String>,
    pub is_current: bool,
    pub max_devices: i64,
    pub device_id: String,
    pub device_identifier: String,
    #[serde(default)]
    pub jti: Option<String>,
    pub iat: i64,
    pub exp: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct VerifyTokenResult {
    pub valid: bool,
    pub reason: Option<String>,
    pub claims: Option<LicenseClaims>,
}

/// Construit un résultat de vérification de jeton invalide.
/// Factorise les retours d'erreur répétés dans `verify_license_token_internal`.
#[inline]
fn token_reject(reason: &str) -> VerifyTokenResult {
    VerifyTokenResult {
        valid: false,
        reason: Some(reason.to_string()),
        claims: None,
    }
}

fn parse_license_date(raw: &str) -> Result<chrono::DateTime<chrono::Utc>, String> {
    let s = raw.trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return Ok(dt.with_timezone(&chrono::Utc));
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S") {
        return Ok(chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(
            naive,
            chrono::Utc,
        ));
    }
    if let Ok(naive_date) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        if let Some(naive_dt) = naive_date.and_hms_opt(0, 0, 0) {
            return Ok(chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(
                naive_dt,
                chrono::Utc,
            ));
        }
    }
    Err(format!("Date mal formée : {}", raw))
}

pub(crate) fn license_public_key_pem() -> String {
    #[cfg(test)]
    if let Some(overridden) = TEST_LICENSE_PUBLIC_KEY_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return overridden;
    }
    let _ = dotenvy::dotenv();
    std::env::var("ORION_LICENSE_PUBLIC_KEY_PEM")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| EMBEDDED_LICENSE_PUBLIC_KEY.to_string())
}

pub fn verify_license_token_internal(
    token: &str,
    school_id: &str,
    expected_device_identifier: &str,
    public_key_pem: &str,
) -> VerifyTokenResult {
    use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};

    if public_key_pem.trim().is_empty()
        || (!public_key_pem.contains("BEGIN PUBLIC KEY")
            && !public_key_pem.contains("BEGIN RSA PUBLIC KEY"))
        || public_key_pem.contains("Configurer ici")
        || public_key_pem.contains("YOUR_PUBLIC_KEY")
        || public_key_pem.contains("PLACEHOLDER")
    {
        return token_reject(
            "Clé publique RSA Orion non configurée — vérification hors ligne impossible",
        );
    }

    let key = match DecodingKey::from_rsa_pem(public_key_pem.as_bytes()) {
        Ok(k) => k,
        Err(e) => return token_reject(&format!("Clé publique RSA invalide : {}", e)),
    };

    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&["orion-license"]);
    validation.validate_exp = true;

    let token_data = match decode::<LicenseClaims>(token, &key, &validation) {
        Ok(d) => d,
        Err(e) => return token_reject(&format!("Token invalide ou expiré : {}", e)),
    };

    let claims = token_data.claims;

    if claims.license_id.trim().is_empty() || claims.license_id != claims.sub {
        return token_reject("Identifiant de licence incohérent dans le jeton");
    }
    if claims.max_devices < 1 {
        return token_reject("Quota d'appareils invalide dans le jeton");
    }
    if claims.device_id.trim().is_empty() || uuid::Uuid::parse_str(&claims.device_id).is_err() {
        return token_reject("Identifiant d'appareil signé invalide");
    }
    if claims.device_identifier.trim().is_empty() {
        return token_reject("Jeton non lié à un appareil");
    }
    let expected = expected_device_identifier.trim();
    if expected.is_empty() {
        return token_reject("Identifiant machine local indisponible — vérification impossible");
    }
    if claims.device_identifier != expected {
        return token_reject("Jeton lié à un autre appareil");
    }

    let now = chrono::Utc::now();
    let now_ts = now.timestamp();

    // Règle temporelle stricte et documentée :
    // - Durée max autorisée du jeton : 7 jours (604 800 secondes)
    // - Tolérance de dérive d'horloge autorisée (clock skew RFC 7519) : 60 secondes
    const MAX_TOKEN_DURATION_SECS: i64 = 7 * 24 * 60 * 60; // 7 jours
    const CLOCK_SKEW_TOLERANCE_SECS: i64 = 60; // 60 secondes

    // 1. Vérification d'un iat futur (au-delà de la tolérance de 60s pour dérive d'horloge)
    if claims.iat > now_ts + CLOCK_SKEW_TOLERANCE_SECS {
        return token_reject("Jeton émis dans le futur (iat futur non autorisé)");
    }

    // 2. Cohérence des claims exp et iat
    if claims.exp <= claims.iat {
        return token_reject("Incohérence des claims du jeton (exp <= iat)");
    }

    // 3. Durée maximale autorisée : 7 jours (+ 60s tolérance dérive d'horloge)
    if claims.exp - claims.iat > MAX_TOKEN_DURATION_SECS + CLOCK_SKEW_TOLERANCE_SECS {
        return token_reject("Durée de validité du jeton supérieure à 7 jours");
    }

    // Vérifier l'émetteur
    if claims.iss != "orion-license" {
        return token_reject("Émetteur de jeton inattendu");
    }

    // Vérifier que le school_id du token correspond bien à l'école demandée
    if claims.school_id != school_id {
        return token_reject("Token émis pour un autre établissement");
    }

    // Une licence archivée ne réautorise jamais l'accès, même avec un jeton
    // encore valide cryptographiquement.
    if !claims.is_current {
        return token_reject("Licence remplacée : le jeton n'est plus autorisé");
    }

    // Vérifier le statut
    if claims.status != "ACTIVE" {
        return token_reject(&format!(
            "Statut de licence non actif dans le jeton : {}",
            claims.status
        ));
    }

    let now = chrono::Utc::now();

    // Vérifier starts_at (date de début)
    if let Some(ref starts) = claims.starts_at {
        if !starts.trim().is_empty() {
            match parse_license_date(starts) {
                Ok(start_dt) if start_dt > now => {
                    return token_reject("Licence pas encore active (date de début dans le futur)");
                }
                Err(e) => return token_reject(&e),
                _ => {}
            }
        }
    }

    // Vérifier expires_at (date d'expiration)
    if let Some(ref expires) = claims.expires_at {
        if !expires.trim().is_empty() {
            match parse_license_date(expires) {
                Ok(exp_dt) if exp_dt <= now => {
                    return token_reject("Licence expirée");
                }
                Err(e) => return token_reject(&e),
                _ => {}
            }
        }
    }

    VerifyTokenResult {
        valid: true,
        reason: None,
        claims: Some(claims),
    }
}

#[tauri::command]
pub fn verify_license_token(
    token: String,
    school_id: String,
    state: State<'_, DbState>,
) -> VerifyTokenResult {
    let conn = match state.0.lock() {
        Ok(c) => c,
        Err(_) => return token_reject("Base locale verrouillée — vérification impossible"),
    };

    let session = match crate::auth_guard::require_authenticated(&conn) {
        Ok(s) => s,
        Err(_) => return token_reject("Session non authentifiée — vérification impossible"),
    };

    if !school_id.trim().is_empty() && school_id.trim() != session.school_id {
        return token_reject("Établissement demandé non autorisé pour ce jeton");
    }

    let device_identifier = match current_device_identifier() {
        Ok(id) => id,
        Err(e) => return token_reject(&e),
    };

    let result = verify_license_token_internal(
        &token,
        &session.school_id,
        &device_identifier,
        &license_public_key_pem(),
    );
    if !result.valid {
        return result;
    }

    let claims = match result.claims.as_ref() {
        Some(c) => c,
        None => return result,
    };

    if claims.school_id != session.school_id {
        return token_reject("Token émis pour un autre établissement");
    }

    let local_current: Option<i64> = conn
        .query_row(
            "SELECT is_current FROM licenses WHERE id = ?1 AND school_id = ?2",
            rusqlite::params![claims.sub, session.school_id],
            |row| row.get(0),
        )
        .optional()
        .unwrap_or(None);

    if local_current == Some(0) {
        return token_reject("Licence remplacée : le jeton n'est plus autorisé");
    }

    result
}

#[cfg(test)]
mod license_tests {
    use super::*;
    use crate::test_keys::*;
    use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};

    fn create_test_token(claims: &LicenseClaims, private_key_pem: &str) -> String {
        let key = EncodingKey::from_rsa_pem(private_key_pem.as_bytes())
            .expect("Clé RSA privée de test valide");
        encode(&Header::new(Algorithm::RS256), claims, &key)
            .expect("Signature du jeton RS256 de test")
    }

    fn sample_valid_claims() -> LicenseClaims {
        let now_dt = chrono::Utc::now();
        let now = now_dt.timestamp();
        LicenseClaims {
            iss: "orion-license".to_string(),
            sub: "lic-001".to_string(),
            license_id: "lic-001".to_string(),
            school_id: "school-abc".to_string(),
            license_key: "ORION-TEST-1234".to_string(),
            status: "ACTIVE".to_string(),
            starts_at: Some((now_dt - chrono::Duration::days(1)).to_rfc3339()),
            expires_at: Some((now_dt + chrono::Duration::days(5)).to_rfc3339()),
            is_current: true,
            max_devices: 1,
            device_id: "d3000000-0000-4000-8000-000000000001".to_string(),
            device_identifier: "device-test".to_string(),
            jti: Some("test-jti".to_string()),
            iat: now,
            exp: now + 5 * 86400,
        }
    }

    #[test]
    fn test_valid_token_accepted() {
        let claims = sample_valid_claims();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(
            res.valid,
            "Le jeton valide doit être accepté: {:?}",
            res.reason
        );
        assert_eq!(res.claims.unwrap().school_id, "school-abc");
    }

    #[test]
    fn test_wrong_key_rejected() {
        let claims = sample_valid_claims();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        // Vérification avec une autre clé publique (Clé B)
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_B,
        );
        assert!(
            !res.valid,
            "Un jeton signé avec une autre clé doit être rejeté"
        );
    }

    #[test]
    fn test_tampered_token_rejected() {
        let claims = sample_valid_claims();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        // Altération d'un caractère dans la signature
        let tampered = if token.ends_with('A') {
            format!("{}B", &token[..token.len() - 1])
        } else {
            format!("{}A", &token[..token.len() - 1])
        };
        let res = verify_license_token_internal(
            &tampered,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(!res.valid, "Un jeton altéré doit être rejeté");
    }

    #[test]
    fn test_expired_token_rejected() {
        let now = chrono::Utc::now().timestamp();
        let mut claims = sample_valid_claims();
        claims.iat = now - 7200;
        claims.exp = now - 3600; // expiré il y a 1 heure
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(!res.valid, "Un jeton expiré doit être rejeté");
    }

    #[test]
    fn test_different_school_id_rejected() {
        let claims = sample_valid_claims();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-pirate",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(
            !res.valid,
            "Un jeton pour un autre établissement doit être rejeté"
        );
        assert!(res.reason.unwrap().contains("autre établissement"));
    }

    #[test]
    fn test_device_identifier_mismatch_rejected() {
        let claims = sample_valid_claims();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-autre",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(
            !res.valid,
            "Un jeton lié à un autre appareil doit être rejeté"
        );
        assert!(res.reason.unwrap().contains("autre appareil"));
    }

    #[test]
    fn test_missing_device_binding_rejected() {
        let mut claims = sample_valid_claims();
        claims.device_identifier = String::new();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(
            !res.valid,
            "Un jeton sans liaison appareil doit être rejeté"
        );
    }

    #[test]
    fn test_invalid_max_devices_rejected() {
        let mut claims = sample_valid_claims();
        claims.max_devices = 0;
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(
            !res.valid,
            "Un quota invalide dans le jeton doit être rejeté"
        );
    }

    #[test]
    fn test_suspended_license_rejected() {
        let mut claims = sample_valid_claims();
        claims.status = "SUSPENDED".to_string();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(!res.valid, "Une licence suspendue doit être rejetée");
    }

    #[test]
    fn test_future_starts_at_rejected() {
        let mut claims = sample_valid_claims();
        claims.starts_at = Some("2035-01-01T00:00:00Z".to_string());
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(
            !res.valid,
            "Une licence dont la date de début est future doit être rejetée"
        );
    }

    #[test]
    fn test_past_expires_at_rejected() {
        let mut claims = sample_valid_claims();
        claims.expires_at = Some("2020-01-01T00:00:00Z".to_string());
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(
            !res.valid,
            "Une licence dont expires_at est dépassé doit être rejetée"
        );
    }

    #[test]
    fn test_future_iat_rejected() {
        let now = chrono::Utc::now().timestamp();
        let mut claims = sample_valid_claims();
        claims.iat = now + 3600;
        claims.exp = claims.iat + 5 * 86400;
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(!res.valid, "Un jeton émis dans le futur doit être rejeté");
        assert!(res.reason.unwrap().contains("iat futur"));
    }

    #[test]
    fn test_token_duration_exceeding_seven_days_rejected() {
        let now = chrono::Utc::now().timestamp();
        let mut claims = sample_valid_claims();
        claims.iat = now;
        claims.exp = now + 8 * 86400; // 8 jours > 7 jours
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(!res.valid, "Un jeton de plus de 7 jours doit être rejeté");
        assert!(res.reason.unwrap().contains("supérieure à 7 jours"));
    }

    #[test]
    fn test_placeholder_key_rejected() {
        let claims = sample_valid_claims();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        const PLACEHOLDER_KEY: &str = "-----BEGIN PUBLIC KEY-----\n# Configurer ici la cle publique RSA correspondant au secret Supabase ORION_LICENSE_PRIVATE_KEY_PEM\n-----END PUBLIC KEY-----";
        let res =
            verify_license_token_internal(&token, "school-abc", "device-test", PLACEHOLDER_KEY);
        assert!(
            !res.valid,
            "Un placeholder de clé publique doit faire échouer la vérification"
        );
        assert!(res.reason.unwrap().contains("non configurée"));
    }

    #[test]
    fn test_unconfigured_key_rejected() {
        let claims = sample_valid_claims();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(&token, "school-abc", "device-test", "");
        assert!(!res.valid, "Une clé publique vide doit être rejetée");
    }

    #[test]
    fn test_date_parser() {
        assert!(parse_license_date("not-a-date").is_err());
        assert!(parse_license_date("2026-99-99").is_err());
        assert!(parse_license_date("2026-11-01T20:00:00Z").is_ok());
        assert!(parse_license_date("2026-11-01 20:00:00").is_ok());
        assert!(parse_license_date("2026-11-01").is_ok());
    }

    #[test]
    fn test_historical_license_token_rejected() {
        let mut claims = sample_valid_claims();
        claims.is_current = false;
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(
            !res.valid,
            "Une licence archivée ne doit jamais réautoriser l'accès"
        );
        assert!(res.reason.unwrap().contains("remplacée"));
    }

    #[test]
    fn test_revoked_license_token_rejected() {
        let mut claims = sample_valid_claims();
        claims.status = "REVOKED".to_string();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(!res.valid, "Une licence révoquée doit être refusée");
    }

    #[test]
    fn test_utc_boundaries_rejected() {
        let now_dt = chrono::Utc::now();
        let mut future = sample_valid_claims();
        future.starts_at = Some((now_dt + chrono::Duration::hours(1)).to_rfc3339());
        let token = create_test_token(&future, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(
            !res.valid,
            "Une licence à starts_at futur doit être refusée"
        );

        let mut expired = sample_valid_claims();
        expired.expires_at = Some((now_dt - chrono::Duration::seconds(1)).to_rfc3339());
        let token = create_test_token(&expired, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(!res.valid, "Une licence expirée doit être refusée");
    }

    #[test]
    fn test_missing_license_id_rejected() {
        #[derive(Serialize)]
        struct ClaimsWithoutLicenseId {
            iss: String,
            sub: String,
            school_id: String,
            license_key: String,
            status: String,
            starts_at: Option<String>,
            expires_at: Option<String>,
            is_current: bool,
            max_devices: i64,
            device_id: String,
            device_identifier: String,
            jti: Option<String>,
            iat: i64,
            exp: i64,
        }
        let now_dt = chrono::Utc::now();
        let now = now_dt.timestamp();
        let incomplete = ClaimsWithoutLicenseId {
            iss: "orion-license".to_string(),
            sub: "lic-001".to_string(),
            school_id: "school-abc".to_string(),
            license_key: "ORION-TEST-1234".to_string(),
            status: "ACTIVE".to_string(),
            starts_at: Some((now_dt - chrono::Duration::days(1)).to_rfc3339()),
            expires_at: Some((now_dt + chrono::Duration::days(5)).to_rfc3339()),
            is_current: true,
            max_devices: 1,
            device_id: "d3000000-0000-4000-8000-000000000001".to_string(),
            device_identifier: "device-test".to_string(),
            jti: Some("test-jti".to_string()),
            iat: now,
            exp: now + 5 * 86400,
        };
        let key = EncodingKey::from_rsa_pem(TEST_RSA_PRIVATE_KEY_A.as_bytes()).unwrap();
        let token = encode(&Header::new(Algorithm::RS256), &incomplete, &key).unwrap();
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(!res.valid, "Un jeton sans license_id doit être rejeté");
        let reason = res.reason.unwrap();
        assert!(
            reason.contains("missing field `license_id`") || reason.contains("license_id"),
            "La raison doit mentionner license_id: {}",
            reason
        );
    }

    #[test]
    fn test_license_id_sub_mismatch_rejected() {
        let mut claims = sample_valid_claims();
        claims.sub = "lic-001".to_string();
        claims.license_id = "lic-different".to_string();
        let token = create_test_token(&claims, TEST_RSA_PRIVATE_KEY_A);
        let res = verify_license_token_internal(
            &token,
            "school-abc",
            "device-test",
            TEST_RSA_PUBLIC_KEY_A,
        );
        assert!(!res.valid, "Un jeton avec license_id != sub doit être rejeté");
        assert!(res.reason.unwrap().contains("incohérent"));
    }

    fn sample_license_record() -> LicenseRec {
        let now_dt = chrono::Utc::now();
        LicenseRec {
            id: "lic-local".to_string(),
            school_id: "school-abc".to_string(),
            license_key: "ORION-ABCD-EFGH-1234".to_string(),
            status: "ACTIVE".to_string(),
            starts_at: Some((now_dt - chrono::Duration::hours(1)).to_rfc3339()),
            expires_at: Some((now_dt + chrono::Duration::days(5)).to_rfc3339()),
            max_devices: Some(1),
            is_current: true,
        }
    }

    #[test]
    fn test_validate_license_record_accepts_current_active() {
        let lic = sample_license_record();
        assert!(validate_license_record(&lic, "school-abc", chrono::Utc::now()).is_ok());
    }

    #[test]
    fn test_validate_license_record_rejects_history_wrong_school_and_bad_dates() {
        let mut lic = sample_license_record();
        lic.is_current = false;
        assert!(validate_license_record(&lic, "school-abc", chrono::Utc::now()).is_err());

        let lic = sample_license_record();
        assert!(validate_license_record(&lic, "school-autre", chrono::Utc::now()).is_err());

        let mut lic = sample_license_record();
        lic.status = "SUPERSEDED".to_string();
        assert!(validate_license_record(&lic, "school-abc", chrono::Utc::now()).is_err());

        let mut lic = sample_license_record();
        lic.starts_at = Some((chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339());
        assert!(validate_license_record(&lic, "school-abc", chrono::Utc::now()).is_err());

        let mut lic = sample_license_record();
        lic.expires_at = Some((chrono::Utc::now() - chrono::Duration::seconds(1)).to_rfc3339());
        assert!(validate_license_record(&lic, "school-abc", chrono::Utc::now()).is_err());

        let mut lic = sample_license_record();
        lic.expires_at = Some("date-invalide".to_string());
        assert!(validate_license_record(&lic, "school-abc", chrono::Utc::now()).is_err());
    }
}

#[derive(Serialize, Deserialize)]
pub struct RoleRec {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

#[tauri::command]
pub fn get_roles(state: State<'_, DbState>) -> Result<Vec<RoleRec>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, name, description FROM roles")
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            Ok(RoleRec {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut roles = Vec::new();
    for r in rows {
        if let Ok(ro) = r {
            roles.push(ro);
        }
    }
    Ok(roles)
}

// ──────────────────────────────────────────────
// COMMANDES : Gestion multi-utilisateurs
// ──────────────────────────────────────────────

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct LocalUserInfo {
    pub user_id: String,
    pub email: String,
    pub username: Option<String>,
    pub status: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub phone: Option<String>,
    pub role_name: Option<String>,
    pub role_id: Option<String>,
    pub profile_id: Option<String>,
    pub staff_id: Option<String>,
    pub staff_name: Option<String>,
    pub created_at: String,
}

#[tauri::command]
pub fn get_school_users(
    school_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<LocalUserInfo>, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base".to_string())?;
    crate::auth_guard::authorize(&conn, &school_id, &["DIRECTION", "SUPER_ADMIN"])?;

    let mut stmt = conn.prepare(
        "SELECT u.id, u.email, u.username, u.status, p.first_name, p.last_name, p.phone,
                r.name as role_name, r.id as role_id, p.id as profile_id, u.created_at,
                p.staff_id, COALESCE(NULLIF(TRIM(s.nom || ' ' || s.prenoms), ''), NULL) as staff_name
         FROM users u
         LEFT JOIN profiles p ON p.user_id = u.id AND p.school_id = ?1 AND p.deleted_at IS NULL
         LEFT JOIN staff s ON s.id = p.staff_id AND s.school_id = ?1
         LEFT JOIN user_roles ur ON ur.user_id = u.id AND ur.school_id = ?1
         LEFT JOIN roles r ON r.id = ur.role_id
         WHERE EXISTS (
             SELECT 1 FROM profiles p2 WHERE p2.user_id = u.id AND p2.school_id = ?1
             UNION
             SELECT 1 FROM user_roles ur2 WHERE ur2.user_id = u.id AND ur2.school_id = ?1
         )
         ORDER BY u.created_at DESC"
    ).map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(rusqlite::params![school_id], |row| {
            Ok(LocalUserInfo {
                user_id: row.get(0)?,
                email: row.get(1)?,
                username: row.get(2)?,
                status: row.get(3)?,
                first_name: row.get(4)?,
                last_name: row.get(5)?,
                phone: row.get(6)?,
                role_name: row.get(7)?,
                role_id: row.get(8)?,
                profile_id: row.get(9)?,
                created_at: row.get(10)?,
                staff_id: row.get(11)?,
                staff_name: row.get(12)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut users = Vec::new();
    for r in rows {
        if let Ok(u) = r {
            users.push(u);
        }
    }
    Ok(users)
}

/// Garde-fou : le rôle SUPER_ADMIN n'est plus attribuable depuis l'espace
/// direction (page Utilisateurs) — ni à la création d'un compte
/// (`create_local_user`), ni lors d'un changement de rôle (`assign_user_role`).
/// Ce rôle est réservé à la gouvernance de l'espace SUPER_ADMIN : il est
/// attribué automatiquement lors de la connexion en ligne
/// (cf. `set_local_user_role`), jamais depuis cette page.
fn guard_super_admin_assignment(
    conn: &rusqlite::Connection,
    _actor_id: &str,
    role_id: &str,
) -> Result<(), String> {
    let target_role: Option<String> = conn
        .query_row(
            "SELECT name FROM roles WHERE id = ?1",
            rusqlite::params![role_id],
            |row| row.get(0),
        )
        .ok();

    if target_role.as_deref() == Some("SUPER_ADMIN") {
        return Err(
            "Le rôle Super administrateur (SUPER_ADMIN) ne peut plus être créé ni attribué \
             depuis l'espace direction. Utilisez l'espace super administrateur."
                .to_string(),
        );
    }
    Ok(())
}

#[tauri::command]
pub fn create_local_user(
    school_id: String,
    username: String,
    email: String,
    password: String,
    first_name: String,
    last_name: String,
    phone: Option<String>,
    role_id: String,
    _actor_id: String,
    staff_id: Option<String>,
    state: State<'_, DbState>,
) -> Result<LocalUserInfo, String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base".to_string())?;

    // (ORI-SEC-003) : Exiger les droits de Direction sur school_id ou SUPER_ADMIN
    let caller = crate::auth_guard::require_direction_or_super_admin(&conn, Some(&school_id))?;

    guard_super_admin_assignment(&conn, &caller.user_id, &role_id)?;

    let username = username.trim().to_string();
    if username.is_empty() {
        return Err("Le nom d'utilisateur est obligatoire.".to_string());
    }
    if password.chars().count() < 6 {
        return Err("Le mot de passe doit contenir au moins 6 caractères.".to_string());
    }

    // Vérifier si l'email existe déjà
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM users WHERE email = ?1",
            rusqlite::params![email],
            |row| row.get(0),
        )
        .unwrap_or(0);

    if exists > 0 {
        return Err(format!(
            "Un utilisateur avec l'email {} existe déjà.",
            email
        ));
    }

    // Vérifier si le nom d'utilisateur est déjà pris (insensible à la casse)
    let username_exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM users WHERE username = ?1 COLLATE NOCASE",
            rusqlite::params![username],
            |row| row.get(0),
        )
        .unwrap_or(0);

    if username_exists > 0 {
        return Err(format!(
            "Le nom d'utilisateur « {} » est déjà utilisé.",
            username
        ));
    }

    let password_hash = bcrypt::hash(&password, bcrypt::DEFAULT_COST)
        .map_err(|e| format!("Erreur de hachage du mot de passe: {}", e))?;

    // Résolution du lien avec le personnel : identifiant fourni par
    // l'interface, sinon rapprochement automatique par email.
    let mut resolved_staff_id: Option<String> = match staff_id {
        Some(sid) if !sid.trim().is_empty() => conn
            .query_row(
                "SELECT id FROM staff WHERE id = ?1 AND school_id = ?2 LIMIT 1",
                rusqlite::params![sid, school_id],
                |row| row.get::<_, String>(0),
            )
            .ok(),
        _ => None,
    };
    if resolved_staff_id.is_none() {
        resolved_staff_id = conn
            .query_row(
                "SELECT id FROM staff
              WHERE school_id = ?1 AND email IS NOT NULL AND lower(email) = lower(?2)
              LIMIT 1",
                rusqlite::params![school_id, email],
                |row| row.get::<_, String>(0),
            )
            .ok();
    }
    if let Some(sid) = &resolved_staff_id {
        let already_linked: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM profiles WHERE school_id = ?1 AND staff_id = ?2",
                rusqlite::params![school_id, sid],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if already_linked > 0 {
            return Err(
                "Ce membre du personnel est déjà rattaché à un compte utilisateur.".to_string(),
            );
        }
    }

    let user_id = format!("local-{}", uuid_v4());
    let profile_id = format!("prof-{}", uuid_v4());
    let role_assign_id = format!("ur-{}", uuid_v4());
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();

    conn.execute(
        "INSERT INTO users (id, email, username, password_hash, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'ACTIVE', ?5, ?5)",
        rusqlite::params![user_id, email, username, password_hash, now],
    )
    .map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT INTO profiles (id, user_id, school_id, first_name, last_name, phone, staff_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        rusqlite::params![profile_id, user_id, school_id, first_name, last_name, phone, resolved_staff_id, now]
    ).map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT INTO user_roles (id, user_id, school_id, role_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![role_assign_id, user_id, school_id, role_id, now]
    ).map_err(|e| e.to_string())?;

    let role_name: Option<String> = conn
        .query_row(
            "SELECT name FROM roles WHERE id = ?1",
            rusqlite::params![role_id],
            |row| row.get(0),
        )
        .ok();

    let staff_name: Option<String> = resolved_staff_id.as_ref().and_then(|sid| {
        conn.query_row(
            "SELECT NULLIF(TRIM(nom || ' ' || prenoms), '') FROM staff WHERE id = ?1",
            rusqlite::params![sid],
            |row| row.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
    });

    Ok(LocalUserInfo {
        user_id,
        email,
        username: Some(username),
        status: "ACTIVE".to_string(),
        first_name: Some(first_name),
        last_name: Some(last_name),
        phone,
        role_name,
        role_id: Some(role_id),
        profile_id: Some(profile_id),
        staff_id: resolved_staff_id,
        staff_name,
        created_at: now,
    })
}

fn uuid_v4() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        nanos,
        nanos & 0xffff,
        (nanos >> 4) & 0xfff,
        0x8000 | (nanos & 0x3fff),
        nanos as u64 * 0x1000000000
    )
}

#[tauri::command]
pub fn toggle_user_status(
    user_id: String,
    new_status: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base".to_string())?;

    // 1. Trouver l'établissement et les rôles de l'utilisateur cible
    let target_school_id: Option<String> = conn
        .query_row(
            "SELECT school_id FROM user_roles WHERE user_id = ?1 LIMIT 1",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .ok();

    let target_is_super: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM user_roles ur
         JOIN roles r ON r.id = ur.role_id
         WHERE ur.user_id = ?1 AND r.name = 'SUPER_ADMIN'",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .unwrap_or(0);

    // 2. Vérification des permissions de l'appelant
    let caller =
        crate::auth_guard::require_direction_or_super_admin(&conn, target_school_id.as_deref())?;

    // 3. Un compte SUPER_ADMIN ne peut être modifié QUE par un SUPER_ADMIN
    if target_is_super > 0 && !caller.is_super_admin {
        return Err("Action refusée : seul un Super Administrateur peut modifier le statut d'un compte Super Admin.".to_string());
    }

    // 4. Empêcher l'auto-suspension du dernier administrateur actif de l'école
    if caller.user_id == user_id && new_status != "ACTIVE" {
        let active_admins: i64 = conn.query_row(
            "SELECT COUNT(DISTINCT ur.user_id) FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             JOIN users u ON u.id = ur.user_id
             WHERE ur.school_id = ?1 AND (r.name = 'DIRECTION' OR r.name = 'SUPER_ADMIN') AND u.status = 'ACTIVE'",
            rusqlite::params![caller.school_id],
            |row| row.get(0),
        ).unwrap_or(0);
        if active_admins <= 1 {
            return Err("Action refusée : impossible de suspendre l'unique administrateur actif de l'établissement.".to_string());
        }
    }

    conn.execute(
        "UPDATE users SET status = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        rusqlite::params![new_status, user_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn assign_user_role(
    user_id: String,
    school_id: String,
    role_id: String,
    _actor_id: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base".to_string())?;

    // (ORI-SEC-003) : Vérification d'autorisation centralisée
    let caller = crate::auth_guard::require_direction_or_super_admin(&conn, Some(&school_id))?;

    let target_role_name: Option<String> = conn
        .query_row(
            "SELECT name FROM roles WHERE id = ?1",
            rusqlite::params![role_id],
            |row| row.get(0),
        )
        .ok();

    // Seul un SUPER_ADMIN peut attribuer le rôle SUPER_ADMIN
    if target_role_name.as_deref() == Some("SUPER_ADMIN") && !caller.is_super_admin {
        return Err(
            "Action refusée : seul un Super Administrateur peut attribuer le rôle SUPER_ADMIN."
                .to_string(),
        );
    }

    // Supprimer l'ancien rôle pour cette école
    conn.execute(
        "DELETE FROM user_roles WHERE user_id = ?1 AND school_id = ?2",
        rusqlite::params![user_id, school_id],
    )
    .map_err(|e| e.to_string())?;

    // Attribuer le nouveau
    let id = format!("ur-{}-{}", user_id, role_id);
    conn.execute(
        "INSERT INTO user_roles (id, user_id, school_id, role_id, created_at) VALUES (?1, ?2, ?3, ?4, CURRENT_TIMESTAMP)",
        rusqlite::params![id, user_id, school_id, role_id]
    ).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_local_user(user_id: String, state: State<'_, DbState>) -> Result<(), String> {
    let conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base".to_string())?;

    let target_school_id: Option<String> = conn
        .query_row(
            "SELECT school_id FROM user_roles WHERE user_id = ?1 LIMIT 1",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .ok();

    let target_is_super: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM user_roles ur
         JOIN roles r ON r.id = ur.role_id
         WHERE ur.user_id = ?1 AND r.name = 'SUPER_ADMIN'",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .unwrap_or(0);

    // (ORI-SEC-003) : Vérification d'autorisation centralisée
    let caller =
        crate::auth_guard::require_direction_or_super_admin(&conn, target_school_id.as_deref())?;

    if target_is_super > 0 && !caller.is_super_admin {
        return Err(
            "Action refusée : seul un Super Administrateur peut supprimer un compte Super Admin."
                .to_string(),
        );
    }

    // Empêcher l'auto-suppression de son propre compte connecté
    if caller.user_id == user_id {
        return Err(
            "Action refusée : vous ne pouvez pas supprimer votre propre compte connecté."
                .to_string(),
        );
    }

    // Supprimer les dépendances dans l'ordre (tokens, user_roles, profiles, users)
    conn.execute(
        "DELETE FROM local_session_tokens WHERE user_id = ?1",
        rusqlite::params![user_id],
    )
    .map_err(|e| format!("Erreur suppression sessions: {}", e))?;
    conn.execute(
        "DELETE FROM user_roles WHERE user_id = ?1",
        rusqlite::params![user_id],
    )
    .map_err(|e| format!("Erreur suppression rôles: {}", e))?;
    conn.execute(
        "DELETE FROM profiles WHERE user_id = ?1",
        rusqlite::params![user_id],
    )
    .map_err(|e| format!("Erreur suppression profil: {}", e))?;
    conn.execute(
        "DELETE FROM users WHERE id = ?1",
        rusqlite::params![user_id],
    )
    .map_err(|e| format!("Erreur suppression utilisateur: {}", e))?;
    Ok(())
}

// ──────────────────────────────────────────────
// COMMANDES : Authentification locale
// (identifiant + mot de passe attribués par la Direction)
// ──────────────────────────────────────────────

#[derive(serde::Serialize, Clone, Debug)]
pub struct LoginProfile {
    pub user_id: String,
    pub email: String,
    pub username: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub role_name: Option<String>,
    pub school_id: String,
    pub session_token: String,
    pub session_expires_at: i64,
}

/// Définit ou change le mot de passe d'un utilisateur (réservé à l'utilisateur lui-même, à sa Direction ou au Super Admin)
#[tauri::command]
pub fn set_user_password(
    user_id: String,
    password: String,
    state: State<'_, DbState>,
) -> Result<(), String> {
    use bcrypt::{hash, DEFAULT_COST};

    if password.chars().count() < 6 {
        return Err("Le mot de passe doit contenir au moins 6 caractères.".to_string());
    }

    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;

    let target_school_id: Option<String> = conn
        .query_row(
            "SELECT school_id FROM user_roles WHERE user_id = ?1 LIMIT 1",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .ok();

    let target_is_super: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM user_roles ur
         JOIN roles r ON r.id = ur.role_id
         WHERE ur.user_id = ?1 AND r.name = 'SUPER_ADMIN'",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .unwrap_or(0);

    // (ORI-SEC-003) : Soit l'utilisateur lui-même, soit la Direction de son école, soit le Super Admin
    let caller =
        crate::auth_guard::require_self_or_direction(&conn, &user_id, target_school_id.as_deref())?;

    if target_is_super > 0 && !caller.is_super_admin && caller.user_id != user_id {
        return Err("Action refusée : seul un Super Administrateur peut modifier le mot de passe d'un Super Admin.".to_string());
    }

    let hashed = hash(&password, DEFAULT_COST).map_err(|e| format!("Erreur hash: {}", e))?;

    conn.execute(
        "UPDATE users SET password_hash = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        rusqlite::params![hashed, user_id],
    )
    .map_err(|e| e.to_string())?;

    // Un changement de mot de passe invalide toutes les restaurations différées.
    crate::auth_guard::revoke_user_session_tokens(&conn, &user_id)?;

    Ok(())
}

/// Vérifie les identifiants individuels contre la base SQLite sans aucun mot de passe maître
pub fn login_local_conn(
    conn: &rusqlite::Connection,
    identifier: &str,
    password: &str,
    school_id: &str,
) -> Result<LoginProfile, String> {
    use bcrypt::verify;

    let ident = identifier.trim();
    if ident.is_empty() || password.is_empty() {
        return Err("Identifiant ou mot de passe incorrect.".to_string());
    }

    let (user_id, email, username, status, hash_str): (
        String,
        String,
        Option<String>,
        String,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT id, email, username, status, password_hash FROM users
         WHERE username = ?1 COLLATE NOCASE OR email = ?1 COLLATE NOCASE
         LIMIT 1",
            rusqlite::params![ident],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .map_err(|_| "Identifiant ou mot de passe incorrect.".to_string())?;

    if status != "ACTIVE" {
        return Err("Ce compte est suspendu. Contactez la direction.".to_string());
    }

    match hash_str {
        None => {
            return Err(
                "Aucun mot de passe défini pour ce compte. Contactez la direction.".to_string(),
            )
        }
        Some(ref s) if s.is_empty() => {
            return Err(
                "Aucun mot de passe défini pour ce compte. Contactez la direction.".to_string(),
            )
        }
        Some(h) => {
            if !verify(password, &h).unwrap_or(false) {
                return Err("Identifiant ou mot de passe incorrect.".to_string());
            }
        }
    }

    let is_super: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM user_roles ur
         JOIN roles r ON r.id = ur.role_id
         WHERE ur.user_id = ?1 AND r.name = 'SUPER_ADMIN'",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .unwrap_or(0);

    // L'établissement de session vient du rôle réel, pas d'un identifiant par défaut.
    let requested = school_id.trim();
    let target_school_id = if is_super > 0 {
        if requested.is_empty() {
            conn.query_row(
                "SELECT school_id FROM user_roles WHERE user_id = ?1 LIMIT 1",
                rusqlite::params![user_id],
                |row| row.get::<_, String>(0),
            )
            .map_err(|_| "Aucun établissement n'est associé à ce compte.".to_string())?
        } else {
            let school_exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM schools WHERE id = ?1",
                    rusqlite::params![requested],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if school_exists == 0 {
                return Err("Établissement introuvable ou supprimé. Accès refusé.".to_string());
            }
            requested.to_string()
        }
    } else {
        if requested.is_empty() {
            return Err("Établissement requis. Accès refusé.".to_string());
        }
        let member: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles WHERE user_id = ?1 AND school_id = ?2",
                rusqlite::params![user_id, requested],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if member == 0 {
            return Err(
                "Ce compte n'appartient pas à cet établissement. Accès refusé.".to_string(),
            );
        }
        requested.to_string()
    };

    let (first_name, last_name, mut role_name): (Option<String>, Option<String>, Option<String>) =
        conn.query_row(
            "SELECT p.first_name, p.last_name, r.name
         FROM users u
         LEFT JOIN profiles p ON p.user_id = u.id AND p.school_id = ?2
         LEFT JOIN user_roles ur ON ur.user_id = u.id AND ur.school_id = ?2
         LEFT JOIN roles r ON r.id = ur.role_id
         WHERE u.id = ?1
         LIMIT 1",
            rusqlite::params![user_id, target_school_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap_or((None, None, None));

    if is_super > 0 {
        role_name = Some("SUPER_ADMIN".to_string());
    }

    crate::auth_guard::establish_local_session(conn, &user_id, &target_school_id)?;
    let issued = crate::auth_guard::issue_local_session_token(conn, &user_id, &target_school_id)?;

    Ok(LoginProfile {
        user_id,
        email,
        username,
        first_name,
        last_name,
        role_name,
        school_id: target_school_id.to_string(),
        session_token: issued.token,
        session_expires_at: issued.expires_at,
    })
}

/// Connexion locale par identifiant (nom d'utilisateur ou email) + mot de passe individuel
#[tauri::command]
pub fn login_local(
    identifier: String,
    password: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<LoginProfile, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    login_local_conn(&conn, &identifier, &password, &school_id)
}

/// Restaure la session locale uniquement à partir d'un jeton opaque valide.
/// Aucun user_id/school_id fourni par le frontend n'est accepté.
#[tauri::command]
pub fn restore_local_session(
    token: String,
    state: State<'_, DbState>,
) -> Result<LoginProfile, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let (session, session_expires_at) =
        crate::auth_guard::restore_session_from_token(&conn, &token)?;

    let (first_name, last_name, role_name): (Option<String>, Option<String>, Option<String>) = conn.query_row(
        "SELECT p.first_name, p.last_name, r.name
         FROM users u
         LEFT JOIN profiles p ON p.user_id = u.id AND (p.school_id = ?2 OR p.school_id IS NULL)
         LEFT JOIN user_roles ur ON ur.user_id = u.id AND (ur.school_id = ?2 OR ur.school_id IS NULL)
         LEFT JOIN roles r ON r.id = ur.role_id
         WHERE u.id = ?1
         LIMIT 1",
        rusqlite::params![session.user_id, session.school_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).unwrap_or((None, None, None));

    let username: Option<String> = conn
        .query_row(
            "SELECT username FROM users WHERE id = ?1",
            rusqlite::params![session.user_id],
            |row| row.get(0),
        )
        .ok()
        .flatten();

    Ok(LoginProfile {
        user_id: session.user_id,
        email: session.email.unwrap_or_default(),
        username,
        first_name,
        last_name,
        role_name: if session.is_super_admin {
            Some("SUPER_ADMIN".to_string())
        } else {
            role_name
        },
        school_id: session.school_id,
        session_token: token,
        session_expires_at,
    })
}

/// Révoque un jeton de session lors de la déconnexion.
#[tauri::command]
pub fn revoke_local_session(token: String, state: State<'_, DbState>) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::revoke_local_session_token(&conn, &token)
}

/// Ferme la session locale courante
#[tauri::command]
pub fn clear_local_session() -> Result<(), String> {
    crate::auth_guard::clear_session();
    crate::sync::set_sync_access_token(None);
    Ok(())
}

#[cfg(test)]
mod finance_tests {
    use super::*;
    use rusqlite::Connection;

    /// Base migrée avec 2 classes, 3 élèves actifs, 1 frais global + 1 frais par classe.
    fn seeded_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::run_migrations(&conn).unwrap();

        conn.execute_batch(
            "INSERT INTO schools (id, name) VALUES ('school-1', 'École de test');
             INSERT INTO academic_years (id, school_id, name, status, is_current)
             VALUES ('y1', 'school-1', '2025-2026', 'ACTIVE', 1);
             INSERT INTO classes (id, school_id, academic_year_id, name, level)
             VALUES ('c1', 'school-1', 'y1', '6ème A', '6ème'),
                    ('c2', 'school-1', 'y1', '5ème B', '5ème');
             INSERT INTO students (id, school_id, first_name, last_name) VALUES
                    ('s1', 'school-1', 'Ali', 'Koné'),
                    ('s2', 'school-1', 'Awa', 'Traoré'),
                    ('s3', 'school-1', 'Yao', 'Mensah');
             INSERT INTO enrollments (id, school_id, academic_year_id, student_id, class_id, status, enrollment_type)
             VALUES ('e1', 'school-1', 'y1', 's1', 'c1', 'ACTIVE', 'NEW'),
                    ('e2', 'school-1', 'y1', 's2', 'c1', 'ACTIVE', 'NEW'),
                    ('e3', 'school-1', 'y1', 's3', 'c2', 'ACTIVE', 'NEW');",
        ).unwrap();

        // Frais global 100,00 + 6ème A 50,00 + 5ème B 20,00 (en centimes)
        insert_fee(&conn, "f_all", "Scolarité", 10_000, "ALL", None);
        insert_fee(&conn, "f_c1", "Transport", 5_000, "CLASS", Some("c1"));
        insert_fee(&conn, "f_c2", "Cantine", 2_000, "CLASS", Some("c2"));

        // s1 soldé (150,00) ; s2 partiel (50,00 sur 150,00) ; s3 impayé (120,00)
        // + un paiement annulé qui ne doit pas compter.
        insert_payment(&conn, "p1", "e1", "s1", 15_000, "ESPECES", "VALID");
        insert_payment(&conn, "p2", "e2", "s2", 5_000, "MOBILE_MONEY", "VALID");
        insert_payment(&conn, "p3", "e3", "s3", 12_000, "ESPECES", "CANCELLED");

        conn
    }

    fn insert_fee(
        conn: &Connection,
        id: &str,
        name: &str,
        amount: i64,
        applies_to: &str,
        class_id: Option<&str>,
    ) {
        conn.execute(
            "INSERT INTO fee_structures (id, school_id, academic_year_id, name, amount, fee_type, applies_to, class_id, level, due_date, is_mandatory, created_at, updated_at)
             VALUES (?1, 'school-1', 'y1', ?2, ?3, 'SCOLARITE', ?4, ?5, NULL, NULL, 1, '2026-01-01', '2026-01-01')",
            rusqlite::params![id, name, amount, applies_to, class_id],
        ).unwrap();
    }

    fn insert_payment(
        conn: &Connection,
        id: &str,
        enrollment_id: &str,
        student_id: &str,
        amount: i64,
        method: &str,
        status: &str,
    ) {
        conn.execute(
            "INSERT INTO payments (id, school_id, academic_year_id, enrollment_id, student_id, fee_structure_id, amount, payment_date, payment_method, receipt_number, recorded_by, status, created_at, updated_at)
             VALUES (?1, 'school-1', 'y1', ?2, ?3, NULL, ?4, '2026-03-01', ?5, ?6, 'system', ?7, '2026-03-01', '2026-03-01')",
            rusqlite::params![id, enrollment_id, student_id, amount, method, format!("RECU-{}", id), status],
        ).unwrap();
    }

    #[test]
    fn dashboard_agrège_les_soldes_par_inscription() {
        let conn = seeded_db();
        let d = build_financial_dashboard(&conn, "school-1", "y1").unwrap();

        // Dû : (100+50) + (100+50) + (100+20) = 420,00
        assert_eq!(d.total_due, 42_000);
        // Payé : 150,00 + 50,00 (le paiement annulé est ignoré)
        assert_eq!(d.total_paid, 20_000);
        assert_eq!(d.remaining_balance, 22_000);
        assert_eq!(d.student_count, 3);
        assert_eq!(d.settled_count, 1);
        assert_eq!(d.partial_count, 1);
        assert_eq!(d.unpaid_count, 1);
        assert_eq!(d.cancelled_payment_count, 1);
        assert!(
            (d.recovery_rate - 47.6).abs() < 0.05,
            "taux = {}",
            d.recovery_rate
        );
    }

    #[test]
    fn dashboard_detail_par_classe_et_impayes() {
        let conn = seeded_db();
        let d = build_financial_dashboard(&conn, "school-1", "y1").unwrap();

        assert_eq!(d.by_class.len(), 2);
        let c1 = d
            .by_class
            .iter()
            .find(|c| c.class_name == "6ème A")
            .unwrap();
        assert_eq!(
            (
                c1.student_count,
                c1.total_due,
                c1.total_paid,
                c1.remaining_balance
            ),
            (2, 30_000, 20_000, 10_000)
        );
        let c2 = d
            .by_class
            .iter()
            .find(|c| c.class_name == "5ème B")
            .unwrap();
        assert_eq!(
            (
                c2.student_count,
                c2.total_due,
                c2.total_paid,
                c2.remaining_balance
            ),
            (1, 12_000, 0, 12_000)
        );

        // Trie des reliquats : le plus gros d'abord (5ème B 120,00 puis 6ème A 100,00)
        assert_eq!(d.debtors.len(), 2);
        assert_eq!(d.debtors[0].last_name, "Mensah");
        assert_eq!(d.debtors[0].status, "IMPAYE");
        assert_eq!(d.debtors[1].last_name, "Traoré");
        assert_eq!(d.debtors[1].status, "PARTIEL");

        let methods: Vec<_> = d
            .by_method
            .iter()
            .map(|m| (m.method.as_str(), m.amount))
            .collect();
        assert_eq!(methods, vec![("ESPECES", 15_000), ("MOBILE_MONEY", 5_000)]);
    }

    #[test]
    fn dashboard_ignore_les_autres_annees_et_eleves_inactifs() {
        let conn = seeded_db();
        conn.execute(
            "UPDATE enrollments SET status = 'DROPPED' WHERE id = 'e3'",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO academic_years (id, school_id, name, status) VALUES ('y2', 'school-1', '2026-2027', 'PLANNED')", []).unwrap();
        conn.execute("INSERT INTO payments (id, school_id, academic_year_id, enrollment_id, student_id, amount, payment_date, payment_method, receipt_number, recorded_by, status, created_at, updated_at)
                      VALUES ('p9', 'school-1', 'y2', 'e1', 's1', 99000, '2026-03-01', 'ESPECES', 'RECU-p9', 'system', 'VALID', '2026-03-01', '2026-03-01')", []).unwrap();

        let d = build_financial_dashboard(&conn, "school-1", "y1").unwrap();
        assert_eq!(d.student_count, 2);
        assert_eq!(d.total_due, 30_000);
        assert_eq!(d.total_paid, 20_000);
    }
}

// ──────────────────────────────────────────────
// Export Excel — Écriture d'un fichier dans le dossier Téléchargements
// ──────────────────────────────────────────────

/// Écrit un fichier (contenu base64) dans le dossier Téléchargements de l'utilisateur
/// et retourne le chemin absolu du fichier créé. Utilisé par l'export Excel du
/// super-admin (les fichiers sont générés côté navigateur puis persistés ici).
#[tauri::command]
pub fn write_download_file(
    app: tauri::AppHandle,
    file_name: String,
    base64_content: String,
    state: State<'_, DbState>,
) -> Result<String, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    let session = crate::auth_guard::require_authenticated(&conn)?;
    crate::auth_guard::require_active_license_for_session(&conn, &session)?;
    use base64::Engine;

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&base64_content)
        .map_err(|e| format!("Contenu base64 invalide : {}", e))?;

    // Dossier cible : Téléchargements de l'utilisateur, sinon données applicatives.
    let dir = app.path().download_dir().unwrap_or_else(|_| {
        app.path()
            .app_data_dir()
            .unwrap_or_else(|_| std::env::temp_dir())
    });

    if !dir.exists() {
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Création du dossier impossible : {}", e))?;
    }

    // Nom de fichier assaini (interdit : /\:*?"<>|)
    let safe_name: String = file_name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c => c,
        })
        .collect();

    if safe_name.trim().is_empty() {
        return Err("Nom de fichier invalide.".to_string());
    }

    let path = dir.join(safe_name);
    std::fs::write(&path, &bytes).map_err(|e| format!("Écriture du fichier impossible : {}", e))?;

    Ok(path.to_string_lossy().to_string())
}

// ── TABLEAU DE BORD : STATISTIQUES DE L'ÉTABLISSEMENT ─────────

/// Profil de l'utilisateur connecté : identité, rôle(s) et fiche personnel
/// éventuelle. Les données proviennent de la base locale, donc disponibles
/// même en mode hors-ligne.
#[tauri::command]
pub fn get_current_user_profile(
    user_id: String,
    school_id: String,
    state: State<'_, DbState>,
) -> Result<crate::models::CurrentUserProfile, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;

    // 1. Identité (table profiles + users)
    let profile: Option<(Option<String>, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT p.first_name, p.last_name, p.phone FROM profiles p
         WHERE p.user_id=?1 AND (p.school_id=?2 OR p.school_id IS NULL) AND p.deleted_at IS NULL
         ORDER BY (p.school_id=?2) DESC
         LIMIT 1",
            rusqlite::params![user_id, school_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .ok();

    let email: Option<String> = conn
        .query_row(
            "SELECT email FROM users WHERE id=?1",
            rusqlite::params![user_id],
            |row| row.get(0),
        )
        .unwrap_or(None);

    // 2. Rôles effectifs
    let mut roles: Vec<String> = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT r.name FROM user_roles ur
             JOIN roles r ON ur.role_id = r.id
             WHERE ur.user_id=?1 AND ur.school_id=?2
             UNION
             SELECT r.name FROM user_roles ur
             JOIN roles r ON ur.role_id = r.id
             WHERE ur.user_id=?1 AND r.name='SUPER_ADMIN'",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params![user_id, school_id], |row| {
                row.get::<_, String>(0)
            })
            .map_err(|e| e.to_string())?;
        for r in rows.filter_map(Result::ok) {
            roles.push(r);
        }
    }

    // 3. Fiche personnel liée (rapprochement par email)
    let staff: Option<(String, Option<String>, Option<String>, Option<String>)> = match &email {
        Some(mail) if !mail.trim().is_empty() && !school_id.trim().is_empty() => conn
            .query_row(
                "SELECT id, fonction, matricule, photo_url FROM staff
             WHERE school_id=?1 AND email IS NOT NULL AND lower(email)=lower(?2)
             LIMIT 1",
                rusqlite::params![school_id, mail],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .ok(),
        _ => None,
    };

    // 4. Nom de l'établissement
    let school_name: Option<String> = if !school_id.trim().is_empty() {
        conn.query_row(
            "SELECT name FROM schools WHERE id=?1",
            rusqlite::params![school_id],
            |row| row.get(0),
        )
        .unwrap_or(None)
    } else {
        None
    };

    Ok(crate::models::CurrentUserProfile {
        first_name: profile.as_ref().and_then(|p| p.0.clone()),
        last_name: profile.as_ref().and_then(|p| p.1.clone()),
        phone: profile.and_then(|p| p.2),
        email,
        roles,
        staff_id: staff.as_ref().map(|s| s.0.clone()),
        fonction: staff.as_ref().and_then(|s| s.1.clone()),
        matricule: staff.as_ref().and_then(|s| s.2.clone()),
        photo: staff.and_then(|s| s.3),
        school_name,
    })
}

/// Statistiques globales de l'établissement pour le tableau de bord :
/// effectif (total / filles / garçons) et personnel (total / professeurs).
#[tauri::command]
pub fn get_school_dashboard_stats(
    school_id: String,
    academic_year_id: String,
    state: State<'_, DbState>,
) -> Result<crate::models::SchoolDashboardStats, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    crate::auth_guard::authorize(
        &conn,
        &school_id,
        &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
    )?;

    // 1. Effectif des élèves inscrits (inscriptions actives de l'année)
    let mut total_students: i64 = 0;
    let mut girls: i64 = 0;
    let mut boys: i64 = 0;
    {
        let mut stmt = conn
            .prepare(
                "SELECT s.gender FROM enrollments e JOIN students s ON s.id = e.student_id
             WHERE e.school_id=?1 AND e.academic_year_id=?2 AND e.status='ACTIVE'",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params![school_id, academic_year_id], |row| {
                row.get::<_, Option<String>>(0)
            })
            .map_err(|e| e.to_string())?;
        for g in rows.filter_map(Result::ok).flatten() {
            total_students += 1;
            match g.trim().to_uppercase().as_str() {
                "F" | "FEMME" | "FEMININ" | "FÉMININ" => girls += 1,
                "M" | "HOMME" | "MASCULIN" => boys += 1,
                _ => {}
            }
        }
    }

    // 2. Personnel : total et professeurs (type « Enseignant » ou fonction contenant « prof »)
    let total_staff: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM staff WHERE school_id=?1",
            rusqlite::params![school_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let teachers: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM staff WHERE school_id=?1 AND est_actif=1
         AND (LOWER(COALESCE(type_personnel,''))='enseignant'
              OR LOWER(COALESCE(fonction,'')) LIKE '%prof%')",
            rusqlite::params![school_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    Ok(crate::models::SchoolDashboardStats {
        total_students,
        girls,
        boys,
        total_staff,
        teachers,
    })
}

// ───────────────────────────────────────────────────────────────────────────
// Importation en masse (Excel / CSV) : Personnel & Structure / Classes
// ───────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct StaffImportRow {
    pub row_number: usize,
    pub matricule: Option<String>,
    pub nom: String,
    pub prenoms: String,
    pub sexe: Option<String>,
    pub date_naissance: Option<String>,
    pub lieu_naissance: Option<String>,
    pub nationalite: Option<String>,
    pub situation_matrimoniale: Option<String>,
    pub nombre_enfants: Option<i64>,
    pub telephone_principal: Option<String>,
    pub telephone_secondaire: Option<String>,
    pub email: Option<String>,
    pub adresse: Option<String>,
    pub type_personnel: Option<String>,
    pub fonction: Option<String>,
    pub statut_professionnel: Option<String>,
    pub categorie: Option<String>,
    pub grade: Option<String>,
    pub diplome_academique: Option<String>,
    pub diplome_professionnel: Option<String>,
    pub specialite: Option<String>,
    pub date_recrutement: Option<String>,
    pub matiere_principale: Option<String>,
    pub volume_horaire_hebdo: Option<f64>,
    pub est_prof_principal: bool,
    pub est_responsable_classe: bool,
    pub statut_administratif: Option<String>,
    pub est_actif: Option<bool>,
    pub observations: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClassImportRow {
    pub row_number: usize,
    pub name: String,
    pub section_name: Option<String>,
    pub level_name: Option<String>,
    pub series_name: Option<String>,
    pub homeroom_teacher_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportRowError {
    pub row_number: usize,
    pub label: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct BatchImportReport {
    pub created: usize,
    pub updated: usize,
    pub skipped: usize,
    pub sections_created: usize,
    pub levels_created: usize,
    pub series_created: usize,
    pub subjects_created: usize,
    pub enrollments_created: usize,
    pub categories_created: usize,
    pub copies_created: usize,
    pub errors: Vec<ImportRowError>,
}

fn find_staff_id_by_ref(
    tx: &rusqlite::Transaction<'_>,
    school_id: &str,
    teacher_ref: &str,
) -> Result<Option<String>, String> {
    tx.query_row(
        "SELECT id FROM staff
         WHERE school_id = ?1
           AND (LOWER(TRIM(COALESCE(matricule, ''))) = LOWER(?2)
             OR LOWER(TRIM(COALESCE(email, ''))) = LOWER(?2)
             OR LOWER(TRIM(nom || ' ' || prenoms)) = LOWER(?2)
             OR LOWER(TRIM(prenoms || ' ' || nom)) = LOWER(?2))
         LIMIT 1",
        rusqlite::params![school_id, teacher_ref],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

fn clean_opt(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn next_staff_matricule(conn: &Connection, school_id: &str, counter: &mut i64) -> String {
    loop {
        *counter += 1;
        let candidate = format!("PER-{:04}", *counter);
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM staff WHERE school_id = ?1 AND LOWER(COALESCE(matricule, '')) = LOWER(?2)",
                rusqlite::params![school_id, candidate],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return candidate;
        }
    }
}

pub fn import_staff_batch_conn(
    conn: &mut rusqlite::Connection,
    school_id: &str,
    rows: &[StaffImportRow],
    duplicate_mode: &str,
) -> Result<BatchImportReport, String> {
    let caller = crate::auth_guard::authorize(conn, school_id, &["DIRECTION"])?;
    let update_duplicates = duplicate_mode.trim().eq_ignore_ascii_case("update");

    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Impossible de démarrer la transaction d'import : {}", e))?;

    let mut report = BatchImportReport::default();

    let mut matricule_counter: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM staff WHERE school_id = ?1",
            rusqlite::params![school_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let now = chrono::Utc::now().to_rfc3339();

    for row in rows {
        let nom = row.nom.trim().to_string();
        let prenoms = row.prenoms.trim().to_string();
        let label = format!("{} {}", nom, prenoms).trim().to_string();

        if nom.is_empty() || prenoms.is_empty() {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label: if label.is_empty() {
                    format!("Ligne {}", row.row_number)
                } else {
                    label
                },
                reason: "Nom et prénoms obligatoires.".to_string(),
            });
            continue;
        }

        let matricule = clean_opt(row.matricule.as_deref());
        let email = clean_opt(row.email.as_deref());

        let existing_id: Option<String> = if let Some(ref mat) = matricule {
            tx.query_row(
                "SELECT id FROM staff WHERE school_id = ?1 AND LOWER(TRIM(COALESCE(matricule, ''))) = LOWER(?2) LIMIT 1",
                rusqlite::params![school_id, mat],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
        } else {
            None
        }
        .or_else(|| {
            email.as_ref().and_then(|mail| {
                tx.query_row(
                    "SELECT id FROM staff WHERE school_id = ?1 AND LOWER(TRIM(COALESCE(email, ''))) = LOWER(?2) LIMIT 1",
                    rusqlite::params![school_id, mail],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten()
            })
        })
        .or_else(|| {
            tx.query_row(
                "SELECT id FROM staff WHERE school_id = ?1 AND LOWER(TRIM(nom)) = LOWER(?2) AND LOWER(TRIM(prenoms)) = LOWER(?3) LIMIT 1",
                rusqlite::params![school_id, nom, prenoms],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        });

        let sexe = clean_opt(row.sexe.as_deref());
        let date_naissance = clean_opt(row.date_naissance.as_deref());
        let lieu_naissance = clean_opt(row.lieu_naissance.as_deref());
        let nationalite = clean_opt(row.nationalite.as_deref());
        let situation_matrimoniale = clean_opt(row.situation_matrimoniale.as_deref());
        let tel_p = clean_opt(row.telephone_principal.as_deref());
        let tel_s = clean_opt(row.telephone_secondaire.as_deref());
        let adresse = clean_opt(row.adresse.as_deref());
        let type_personnel = clean_opt(row.type_personnel.as_deref());
        let fonction = clean_opt(row.fonction.as_deref());
        let statut_pro = clean_opt(row.statut_professionnel.as_deref());
        let categorie = clean_opt(row.categorie.as_deref());
        let grade = clean_opt(row.grade.as_deref());
        let diplome_acad = clean_opt(row.diplome_academique.as_deref());
        let diplome_pro = clean_opt(row.diplome_professionnel.as_deref());
        let specialite = clean_opt(row.specialite.as_deref());
        let date_recrutement = clean_opt(row.date_recrutement.as_deref());
        let matiere_principale = clean_opt(row.matiere_principale.as_deref());
        let observations = clean_opt(row.observations.as_deref());
        let statut_admin = clean_opt(row.statut_administratif.as_deref());
        let est_actif_int = if row.est_actif.unwrap_or(true) { 1i64 } else { 0i64 };
        let est_pp_int = if row.est_prof_principal { 1i64 } else { 0i64 };
        let est_rc_int = if row.est_responsable_classe { 1i64 } else { 0i64 };

        if let Some(staff_id) = existing_id {
            if !update_duplicates {
                report.skipped += 1;
                continue;
            }

            tx.execute(
                "UPDATE staff SET
                    matricule = COALESCE(?1, matricule),
                    nom = ?2,
                    prenoms = ?3,
                    sexe = COALESCE(?4, sexe),
                    date_naissance = COALESCE(?5, date_naissance),
                    lieu_naissance = COALESCE(?6, lieu_naissance),
                    nationalite = COALESCE(?7, nationalite),
                    situation_matrimoniale = COALESCE(?8, situation_matrimoniale),
                    nombre_enfants = COALESCE(?9, nombre_enfants),
                    telephone_principal = COALESCE(?10, telephone_principal),
                    telephone_secondaire = COALESCE(?11, telephone_secondaire),
                    email = COALESCE(?12, email),
                    adresse = COALESCE(?13, adresse),
                    type_personnel = COALESCE(?14, type_personnel),
                    fonction = COALESCE(?15, fonction),
                    statut_professionnel = COALESCE(?16, statut_professionnel),
                    categorie = COALESCE(?17, categorie),
                    grade = COALESCE(?18, grade),
                    diplome_academique = COALESCE(?19, diplome_academique),
                    diplome_professionnel = COALESCE(?20, diplome_professionnel),
                    specialite = COALESCE(?21, specialite),
                    date_recrutement = COALESCE(?22, date_recrutement),
                    matiere_principale = COALESCE(?23, matiere_principale),
                    volume_horaire_hebdo = COALESCE(?24, volume_horaire_hebdo),
                    est_prof_principal = CASE WHEN ?25 = 1 THEN 1 ELSE est_prof_principal END,
                    est_responsable_classe = CASE WHEN ?26 = 1 THEN 1 ELSE est_responsable_classe END,
                    statut_administratif = COALESCE(?27, statut_administratif),
                    est_actif = ?28,
                    observations = COALESCE(?29, observations),
                    updated_by = ?30,
                    updated_at = ?31
                 WHERE id = ?32 AND school_id = ?33",
                rusqlite::params![
                    matricule,
                    nom,
                    prenoms,
                    sexe,
                    date_naissance,
                    lieu_naissance,
                    nationalite,
                    situation_matrimoniale,
                    row.nombre_enfants,
                    tel_p,
                    tel_s,
                    email,
                    adresse,
                    type_personnel,
                    fonction,
                    statut_pro,
                    categorie,
                    grade,
                    diplome_acad,
                    diplome_pro,
                    specialite,
                    date_recrutement,
                    matiere_principale,
                    row.volume_horaire_hebdo,
                    est_pp_int,
                    est_rc_int,
                    statut_admin,
                    est_actif_int,
                    observations,
                    caller.user_id,
                    now,
                    staff_id,
                    school_id,
                ],
            )
            .map_err(|e| format!("Erreur mise à jour personnel : {}", e))?;

            enqueue_entity(&tx, "staff", school_id, &staff_id);
            report.updated += 1;
        } else {
            let new_id = uuid::Uuid::new_v4().to_string();
            let final_matricule = match matricule {
                Some(m) => m,
                None => next_staff_matricule(&tx, school_id, &mut matricule_counter),
            };
            let final_statut = statut_admin.unwrap_or_else(|| "Actif".to_string());

            tx.execute(
                "INSERT INTO staff (
                    id, school_id, matricule, nom, prenoms, sexe, date_naissance, lieu_naissance,
                    nationalite, situation_matrimoniale, nombre_enfants,
                    telephone_principal, telephone_secondaire, email, adresse,
                    type_personnel, fonction, statut_professionnel, categorie, grade,
                    diplome_academique, diplome_professionnel, specialite, date_recrutement,
                    matiere_principale, volume_horaire_hebdo, est_prof_principal, est_responsable_classe,
                    statut_administratif, est_actif, observations, created_by, updated_by, created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                    ?9, ?10, ?11,
                    ?12, ?13, ?14, ?15,
                    ?16, ?17, ?18, ?19, ?20,
                    ?21, ?22, ?23, ?24,
                    ?25, ?26, ?27, ?28,
                    ?29, ?30, ?31, ?32, ?32, ?33, ?33
                 )",
                rusqlite::params![
                    new_id,
                    school_id,
                    final_matricule,
                    nom,
                    prenoms,
                    sexe,
                    date_naissance,
                    lieu_naissance,
                    nationalite,
                    situation_matrimoniale,
                    row.nombre_enfants,
                    tel_p,
                    tel_s,
                    email,
                    adresse,
                    type_personnel,
                    fonction,
                    statut_pro,
                    categorie,
                    grade,
                    diplome_acad,
                    diplome_pro,
                    specialite,
                    date_recrutement,
                    matiere_principale,
                    row.volume_horaire_hebdo,
                    est_pp_int,
                    est_rc_int,
                    final_statut,
                    est_actif_int,
                    observations,
                    caller.user_id,
                    now,
                ],
            )
            .map_err(|e| format!("Erreur insertion personnel : {}", e))?;

            enqueue_entity(&tx, "staff", school_id, &new_id);
            report.created += 1;
        }
    }

    tx.commit()
        .map_err(|e| format!("Erreur validation transaction import personnel : {}", e))?;

    Ok(report)
}

#[tauri::command]
pub fn import_staff_batch(
    school_id: String,
    rows: Vec<StaffImportRow>,
    duplicate_mode: String,
    state: State<'_, DbState>,
) -> Result<BatchImportReport, String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    import_staff_batch_conn(&mut conn, &school_id, &rows, &duplicate_mode)
}

fn find_or_create_section(
    tx: &rusqlite::Transaction<'_>,
    school_id: &str,
    section_name: &str,
    now: &str,
    sections_created: &mut usize,
) -> Result<String, String> {
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM sections WHERE school_id = ?1 AND LOWER(TRIM(name)) = LOWER(TRIM(?2)) LIMIT 1",
            rusqlite::params![school_id, section_name],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    if let Some(id) = existing {
        return Ok(id);
    }

    let id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO sections (id, school_id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        rusqlite::params![id, school_id, section_name.trim(), now],
    )
    .map_err(|e| format!("Erreur création section : {}", e))?;
    enqueue_entity(tx, "sections", school_id, &id);
    *sections_created += 1;
    Ok(id)
}

fn find_or_create_level(
    tx: &rusqlite::Transaction<'_>,
    school_id: &str,
    section_name: Option<&str>,
    level_name: &str,
    now: &str,
    sections_created: &mut usize,
    levels_created: &mut usize,
) -> Result<String, String> {
    let resolved_section_id = match section_name.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sec) => Some(find_or_create_section(tx, school_id, sec, now, sections_created)?),
        None => None,
    };

    let existing: Option<String> = if let Some(ref sec_id) = resolved_section_id {
        tx.query_row(
            "SELECT id FROM levels WHERE school_id = ?1 AND section_id = ?2 AND LOWER(TRIM(name)) = LOWER(TRIM(?3)) LIMIT 1",
            rusqlite::params![school_id, sec_id, level_name],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
    } else {
        tx.query_row(
            "SELECT id FROM levels WHERE school_id = ?1 AND LOWER(TRIM(name)) = LOWER(TRIM(?2)) LIMIT 1",
            rusqlite::params![school_id, level_name],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
    };

    if let Some(id) = existing {
        return Ok(id);
    }

    let sec_id = match resolved_section_id {
        Some(id) => id,
        None => find_or_create_section(tx, school_id, "Général", now, sections_created)?,
    };

    let next_order: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(level_order), 0) + 1 FROM levels WHERE school_id = ?1",
            rusqlite::params![school_id],
            |r| r.get(0),
        )
        .unwrap_or(1);

    let id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO levels (id, school_id, section_id, name, level_order, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        rusqlite::params![id, school_id, sec_id, level_name.trim(), next_order, now],
    )
    .map_err(|e| format!("Erreur création niveau : {}", e))?;
    enqueue_entity(tx, "levels", school_id, &id);
    *levels_created += 1;
    Ok(id)
}

fn find_or_create_series(
    tx: &rusqlite::Transaction<'_>,
    school_id: &str,
    level_id: &str,
    series_name: &str,
    now: &str,
    series_created: &mut usize,
) -> Result<String, String> {
    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM series WHERE school_id = ?1 AND level_id = ?2 AND LOWER(TRIM(name)) = LOWER(TRIM(?3)) LIMIT 1",
            rusqlite::params![school_id, level_id, series_name],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;

    if let Some(id) = existing {
        return Ok(id);
    }

    let id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO series (id, school_id, level_id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        rusqlite::params![id, school_id, level_id, series_name.trim(), now],
    )
    .map_err(|e| format!("Erreur création série : {}", e))?;
    enqueue_entity(tx, "series", school_id, &id);
    *series_created += 1;
    Ok(id)
}

pub fn import_classes_batch_conn(
    conn: &mut rusqlite::Connection,
    school_id: &str,
    academic_year_id: &str,
    rows: &[ClassImportRow],
    duplicate_mode: &str,
) -> Result<BatchImportReport, String> {
    crate::auth_guard::authorize(conn, school_id, &["DIRECTION"])?;
    ensure_year_is_open(conn, school_id, academic_year_id)?;
    let update_duplicates = duplicate_mode.trim().eq_ignore_ascii_case("update");

    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Impossible de démarrer la transaction d'import classes : {}", e))?;

    let mut report = BatchImportReport::default();

    let now = chrono::Utc::now().to_rfc3339();

    for row in rows {
        let name = row.name.trim().to_string();
        if name.is_empty() {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label: format!("Ligne {}", row.row_number),
                reason: "Nom de classe obligatoire manquant.".to_string(),
            });
            continue;
        }

        let section_name = clean_opt(row.section_name.as_deref());
        let level_name = clean_opt(row.level_name.as_deref());
        let series_name = clean_opt(row.series_name.as_deref());
        let teacher_ref = clean_opt(row.homeroom_teacher_ref.as_deref());

        if series_name.is_some() && level_name.is_none() {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label: name,
                reason: "Une série nécessite qu'un niveau soit renseigné.".to_string(),
            });
            continue;
        }

        let homeroom_teacher_id: Option<String> = if let Some(ref tref) = teacher_ref {
            let found = find_staff_id_by_ref(&tx, school_id, tref)?;
            if found.is_none() {
                report.errors.push(ImportRowError {
                    row_number: row.row_number,
                    label: name,
                    reason: format!("Professeur titulaire introuvable : '{}'.", tref),
                });
                continue;
            }
            found
        } else {
            None
        };

        let level_id: Option<String> = if let Some(ref lvl) = level_name {
            Some(find_or_create_level(
                &tx,
                school_id,
                section_name.as_deref(),
                lvl,
                &now,
                &mut report.sections_created,
                &mut report.levels_created,
            )?)
        } else {
            if let Some(ref sec) = section_name {
                let _ = find_or_create_section(&tx, school_id, sec, &now, &mut report.sections_created)?;
            }
            None
        };

        let series_id: Option<String> = match (&series_name, &level_id) {
            (Some(ser), Some(lvl_id)) => Some(find_or_create_series(
                &tx,
                school_id,
                lvl_id,
                ser,
                &now,
                &mut report.series_created,
            )?),
            _ => None,
        };

        let existing_class_id: Option<String> = tx
            .query_row(
                "SELECT id FROM classes WHERE school_id = ?1 AND academic_year_id = ?2 AND LOWER(TRIM(name)) = LOWER(TRIM(?3)) LIMIT 1",
                rusqlite::params![school_id, academic_year_id, name],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if let Some(cls_id) = existing_class_id {
            if !update_duplicates {
                report.skipped += 1;
                continue;
            }
            tx.execute(
                "UPDATE classes SET
                    level = COALESCE(?1, level),
                    level_id = COALESCE(?2, level_id),
                    series_id = COALESCE(?3, series_id),
                    homeroom_teacher_id = COALESCE(?4, homeroom_teacher_id)
                 WHERE id = ?5 AND school_id = ?6",
                rusqlite::params![
                    level_name,
                    level_id,
                    series_id,
                    homeroom_teacher_id,
                    cls_id,
                    school_id
                ],
            )
            .map_err(|e| format!("Erreur mise à jour classe : {}", e))?;
            enqueue_entity(&tx, "classes", school_id, &cls_id);
            report.updated += 1;
        } else {
            let cls_id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO classes (id, school_id, academic_year_id, name, level, level_id, series_id, homeroom_teacher_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                rusqlite::params![
                    cls_id,
                    school_id,
                    academic_year_id,
                    name,
                    level_name,
                    level_id,
                    series_id,
                    homeroom_teacher_id
                ],
            )
            .map_err(|e| format!("Erreur insertion classe : {}", e))?;
            enqueue_entity(&tx, "classes", school_id, &cls_id);
            report.created += 1;
        }
    }

    tx.commit()
        .map_err(|e| format!("Erreur validation transaction import classes : {}", e))?;

    Ok(report)
}

#[tauri::command]
pub fn import_classes_batch(
    school_id: String,
    academic_year_id: String,
    rows: Vec<ClassImportRow>,
    duplicate_mode: String,
    state: State<'_, DbState>,
) -> Result<BatchImportReport, String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    import_classes_batch_conn(&mut conn, &school_id, &academic_year_id, &rows, &duplicate_mode)
}

#[derive(Debug, Clone, Deserialize)]
pub struct SubjectImportRow {
    pub row_number: usize,
    pub subject_name: String,
    pub subject_code: Option<String>,
    pub class_name: String,
    pub coefficient: f64,
    pub weekly_hours: Option<f64>,
    pub subject_type: Option<String>,
    pub is_mandatory: Option<bool>,
    pub teacher_ref: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StudentImportRow {
    pub row_number: usize,
    pub matricule: Option<String>,
    pub last_name: String,
    pub first_name: String,
    pub gender: Option<String>,
    pub birth_date: Option<String>,
    pub birth_place: Option<String>,
    pub class_name: String,
    pub enrollment_type: Option<String>,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub parent_name: Option<String>,
    pub parent_phone: Option<String>,
    pub parent_email: Option<String>,
    pub blood_type: Option<String>,
    pub medical_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StudentExportRow {
    pub id: String,
    pub student_id: String,
    pub class_id: Option<String>,
    pub class_name: Option<String>,
    pub matricule: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub birth_date: Option<String>,
    pub birth_place: Option<String>,
    pub gender: Option<String>,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub parent_name: Option<String>,
    pub parent_phone: Option<String>,
    pub parent_email: Option<String>,
    pub blood_type: Option<String>,
    pub medical_notes: Option<String>,
    pub enrollment_type: Option<String>,
}

fn next_subject_code(tx: &rusqlite::Transaction<'_>, school_id: &str, name: &str) -> String {
    let base: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(4)
        .collect::<String>()
        .to_uppercase();
    let prefix = if base.is_empty() { "MAT".to_string() } else { base };
    for idx in 1..10_000 {
        let candidate = if idx == 1 {
            prefix.clone()
        } else {
            format!("{}-{}", prefix, idx)
        };
        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM subjects WHERE school_id = ?1 AND LOWER(COALESCE(code, '')) = LOWER(?2)",
                rusqlite::params![school_id, candidate],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return candidate;
        }
    }
    uuid::Uuid::new_v4().simple().to_string()[..6].to_uppercase()
}

pub fn get_all_class_subjects_conn(
    conn: &rusqlite::Connection,
    school_id: &str,
    academic_year_id: &str,
) -> Result<Vec<crate::models::ClassSubject>, String> {
    crate::auth_guard::authorize(
        conn,
        school_id,
        &["DIRECTION", "SECRETAIRE", "PROFESSEUR"],
    )?;
    let mut stmt = conn
        .prepare(
            "SELECT cs.id, cs.school_id, cs.academic_year_id, cs.class_id, cs.subject_id,
                cs.teacher_id, cs.coefficient,
                s.name, s.code, c.name,
                (st.prenoms || ' ' || st.nom),
                cs.weekly_hours, cs.subject_type, cs.is_mandatory, cs.order_index, cs.color_icon
             FROM class_subjects cs
             JOIN subjects s ON cs.subject_id = s.id
             JOIN classes c ON cs.class_id = c.id
             LEFT JOIN staff st ON cs.teacher_id = st.id AND st.school_id = cs.school_id
             WHERE cs.school_id = ?1 AND cs.academic_year_id = ?2
             ORDER BY c.name, s.name",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(rusqlite::params![school_id, academic_year_id], |row| {
            let is_mandatory_int: Option<i64> = row.get(13)?;
            Ok(crate::models::ClassSubject {
                id: row.get(0)?,
                school_id: row.get(1)?,
                academic_year_id: row.get(2)?,
                class_id: row.get(3)?,
                subject_id: row.get(4)?,
                teacher_id: row.get(5)?,
                coefficient: row.get(6)?,
                subject_name: row.get(7)?,
                subject_code: row.get(8)?,
                class_name: row.get(9)?,
                teacher_name: row.get(10)?,
                weekly_hours: row.get(11)?,
                subject_type: row.get(12)?,
                is_mandatory: is_mandatory_int.map(|v| v != 0),
                order_index: row.get(14)?,
                color_icon: row.get(15)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut res = Vec::new();
    for r in rows {
        res.push(r.map_err(|e| e.to_string())?);
    }
    Ok(res)
}

#[tauri::command]
pub fn get_all_class_subjects(
    school_id: String,
    academic_year_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<crate::models::ClassSubject>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    get_all_class_subjects_conn(&conn, &school_id, &academic_year_id)
}

pub fn import_subjects_batch_conn(
    conn: &mut rusqlite::Connection,
    school_id: &str,
    academic_year_id: &str,
    rows: &[SubjectImportRow],
    duplicate_mode: &str,
) -> Result<BatchImportReport, String> {
    crate::auth_guard::authorize(conn, school_id, &["DIRECTION"])?;
    ensure_year_is_open(conn, school_id, academic_year_id)?;
    let update_duplicates = duplicate_mode.trim().eq_ignore_ascii_case("update");

    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Impossible de démarrer la transaction d'import matières : {}", e))?;

    let mut report = BatchImportReport::default();
    let now = chrono::Utc::now().to_rfc3339();

    for row in rows {
        let subject_name = row.subject_name.trim().to_string();
        let class_name = row.class_name.trim().to_string();
        let label = format!("{} / {}", subject_name, class_name);

        if subject_name.is_empty() || class_name.is_empty() {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label,
                reason: "Matière et classe obligatoires.".to_string(),
            });
            continue;
        }
        if !row.coefficient.is_finite() || row.coefficient <= 0.0 {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label,
                reason: "Coefficient invalide (doit être > 0).".to_string(),
            });
            continue;
        }

        let class_id: Option<String> = tx
            .query_row(
                "SELECT id FROM classes WHERE school_id = ?1 AND academic_year_id = ?2 AND LOWER(TRIM(name)) = LOWER(TRIM(?3)) LIMIT 1",
                rusqlite::params![school_id, academic_year_id, class_name],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let Some(class_id) = class_id else {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label,
                reason: format!("Classe introuvable pour l'année sélectionnée : '{}'.", class_name),
            });
            continue;
        };

        let teacher_ref = clean_opt(row.teacher_ref.as_deref());
        let teacher_id: Option<String> = if let Some(ref tref) = teacher_ref {
            let found = find_staff_id_by_ref(&tx, school_id, tref)?;
            if found.is_none() {
                report.errors.push(ImportRowError {
                    row_number: row.row_number,
                    label,
                    reason: format!("Professeur introuvable : '{}'.", tref),
                });
                continue;
            }
            found
        } else {
            None
        };

        let requested_code = clean_opt(row.subject_code.as_deref());
        let color = clean_opt(row.color.as_deref());

        let existing_subject: Option<String> = tx
            .query_row(
                "SELECT id FROM subjects
                 WHERE school_id = ?1
                   AND (LOWER(TRIM(name)) = LOWER(TRIM(?2))
                     OR (?3 IS NOT NULL AND LOWER(TRIM(COALESCE(code, ''))) = LOWER(TRIM(?3))))
                 LIMIT 1",
                rusqlite::params![school_id, subject_name, requested_code],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let subject_id = if let Some(sid) = existing_subject {
            sid
        } else {
            let sid = uuid::Uuid::new_v4().to_string();
            let final_code = requested_code.unwrap_or_else(|| next_subject_code(&tx, school_id, &subject_name));
            tx.execute(
                "INSERT INTO subjects (id, school_id, name, code, color, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                rusqlite::params![sid, school_id, subject_name, final_code, color, now],
            )
            .map_err(|e| format!("Erreur création matière : {}", e))?;
            enqueue_entity(&tx, "subjects", school_id, &sid);
            report.subjects_created += 1;
            sid
        };

        let subject_type = clean_opt(row.subject_type.as_deref());
        let is_mandatory_int = if row.is_mandatory.unwrap_or(true) { 1i64 } else { 0i64 };

        let existing_cs_id: Option<String> = tx
            .query_row(
                "SELECT id FROM class_subjects WHERE academic_year_id = ?1 AND class_id = ?2 AND subject_id = ?3 LIMIT 1",
                rusqlite::params![academic_year_id, class_id, subject_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let cs_id = if let Some(existing_id) = existing_cs_id {
            if !update_duplicates {
                report.skipped += 1;
                continue;
            }
            tx.execute(
                "UPDATE class_subjects SET
                    coefficient = ?1,
                    teacher_id = COALESCE(?2, teacher_id),
                    weekly_hours = COALESCE(?3, weekly_hours),
                    subject_type = COALESCE(?4, subject_type),
                    is_mandatory = ?5,
                    updated_at = ?6
                 WHERE id = ?7 AND school_id = ?8",
                rusqlite::params![
                    row.coefficient,
                    teacher_id,
                    row.weekly_hours,
                    subject_type,
                    is_mandatory_int,
                    now,
                    existing_id,
                    school_id
                ],
            )
            .map_err(|e| format!("Erreur mise à jour coefficient : {}", e))?;
            enqueue_entity(&tx, "class_subjects", school_id, &existing_id);
            report.updated += 1;
            existing_id
        } else {
            let new_cs_id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO class_subjects (id, school_id, academic_year_id, class_id, subject_id, teacher_id, coefficient, weekly_hours, subject_type, is_mandatory, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
                rusqlite::params![
                    new_cs_id,
                    school_id,
                    academic_year_id,
                    class_id,
                    subject_id,
                    teacher_id,
                    row.coefficient,
                    row.weekly_hours,
                    subject_type,
                    is_mandatory_int,
                    now
                ],
            )
            .map_err(|e| format!("Erreur affectation matière/classe : {}", e))?;
            enqueue_entity(&tx, "class_subjects", school_id, &new_cs_id);
            report.created += 1;
            new_cs_id
        };

        if let Some(ref tid) = teacher_id {
            let ta_exists: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM teacher_assignments WHERE school_id = ?1 AND academic_year_id = ?2 AND teacher_id = ?3 AND class_subject_id = ?4",
                    rusqlite::params![school_id, academic_year_id, tid, cs_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if ta_exists == 0 {
                let ta_id = uuid::Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO teacher_assignments (id, school_id, academic_year_id, teacher_id, class_subject_id, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                    rusqlite::params![ta_id, school_id, academic_year_id, tid, cs_id, now],
                )
                .map_err(|e| format!("Erreur affectation enseignant : {}", e))?;
                enqueue_entity(&tx, "teacher_assignments", school_id, &ta_id);
            }
        }
    }

    tx.commit()
        .map_err(|e| format!("Erreur validation transaction import matières : {}", e))?;

    Ok(report)
}

#[tauri::command]
pub fn import_subjects_batch(
    school_id: String,
    academic_year_id: String,
    rows: Vec<SubjectImportRow>,
    duplicate_mode: String,
    state: State<'_, DbState>,
) -> Result<BatchImportReport, String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    import_subjects_batch_conn(&mut conn, &school_id, &academic_year_id, &rows, &duplicate_mode)
}

pub fn get_students_export_conn(
    conn: &rusqlite::Connection,
    school_id: &str,
    academic_year_id: &str,
) -> Result<Vec<StudentExportRow>, String> {
    crate::auth_guard::authorize(
        conn,
        school_id,
        &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
    )?;
    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.student_id, e.class_id, c.name,
                    s.matricule, s.first_name, s.last_name, s.birth_date, s.birth_place,
                    s.gender, s.address, s.phone, s.parent_name, s.parent_phone,
                    s.parent_email, s.blood_type, s.medical_notes, e.enrollment_type
             FROM enrollments e
             JOIN students s ON e.student_id = s.id
             LEFT JOIN classes c ON e.class_id = c.id
             WHERE e.school_id = ?1 AND e.academic_year_id = ?2
             ORDER BY c.name ASC, s.last_name ASC, s.first_name ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(rusqlite::params![school_id, academic_year_id], |row| {
            Ok(StudentExportRow {
                id: row.get(0)?,
                student_id: row.get(1)?,
                class_id: row.get(2)?,
                class_name: row.get(3)?,
                matricule: row.get(4)?,
                first_name: row.get(5)?,
                last_name: row.get(6)?,
                birth_date: row.get(7)?,
                birth_place: row.get(8)?,
                gender: row.get(9)?,
                address: row.get(10)?,
                phone: row.get(11)?,
                parent_name: row.get(12)?,
                parent_phone: row.get(13)?,
                parent_email: row.get(14)?,
                blood_type: row.get(15)?,
                medical_notes: row.get(16)?,
                enrollment_type: row.get(17)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut res = Vec::new();
    for r in rows {
        res.push(r.map_err(|e| e.to_string())?);
    }
    Ok(res)
}

#[tauri::command]
pub fn get_students_export(
    school_id: String,
    academic_year_id: String,
    state: State<'_, DbState>,
) -> Result<Vec<StudentExportRow>, String> {
    let conn = state.0.lock().map_err(|_| "Base verrouillée".to_string())?;
    get_students_export_conn(&conn, &school_id, &academic_year_id)
}

fn next_student_matricule(
    tx: &rusqlite::Transaction<'_>,
    school_id: &str,
    counter: &mut i64,
) -> String {
    loop {
        *counter += 1;
        let candidate = format!("EL-{:04}", *counter);
        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM students WHERE school_id = ?1 AND LOWER(COALESCE(matricule, '')) = LOWER(?2)",
                rusqlite::params![school_id, candidate],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return candidate;
        }
    }
}

pub fn import_students_batch_conn(
    conn: &mut rusqlite::Connection,
    school_id: &str,
    academic_year_id: &str,
    rows: &[StudentImportRow],
    duplicate_mode: &str,
) -> Result<BatchImportReport, String> {
    crate::auth_guard::authorize(conn, school_id, &["DIRECTION"])?;
    ensure_year_is_open(conn, school_id, academic_year_id)?;
    let update_duplicates = duplicate_mode.trim().eq_ignore_ascii_case("update");

    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Impossible de démarrer la transaction d'import élèves : {}", e))?;

    let mut report = BatchImportReport::default();
    let mut matricule_counter: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM students WHERE school_id = ?1",
            rusqlite::params![school_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let now = chrono::Utc::now().to_rfc3339();

    for row in rows {
        let last_name = row.last_name.trim().to_string();
        let first_name = row.first_name.trim().to_string();
        let class_name = row.class_name.trim().to_string();
        let label = format!("{} {}", last_name, first_name).trim().to_string();

        if last_name.is_empty() || first_name.is_empty() || class_name.is_empty() {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label: if label.is_empty() {
                    format!("Ligne {}", row.row_number)
                } else {
                    label
                },
                reason: "Nom, prénoms et classe obligatoires.".to_string(),
            });
            continue;
        }

        let class_id: Option<String> = tx
            .query_row(
                "SELECT id FROM classes WHERE school_id = ?1 AND academic_year_id = ?2 AND LOWER(TRIM(name)) = LOWER(TRIM(?3)) LIMIT 1",
                rusqlite::params![school_id, academic_year_id, class_name],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let Some(class_id) = class_id else {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label,
                reason: format!("Classe introuvable pour l'année sélectionnée : '{}'.", class_name),
            });
            continue;
        };

        let matricule = clean_opt(row.matricule.as_deref());
        let gender = clean_opt(row.gender.as_deref());
        let birth_date = clean_opt(row.birth_date.as_deref());
        let birth_place = clean_opt(row.birth_place.as_deref());
        let address = clean_opt(row.address.as_deref());
        let phone = clean_opt(row.phone.as_deref());
        let parent_name = clean_opt(row.parent_name.as_deref());
        let parent_phone = clean_opt(row.parent_phone.as_deref());
        let parent_email = clean_opt(row.parent_email.as_deref());
        let blood_type = clean_opt(row.blood_type.as_deref());
        let medical_notes = clean_opt(row.medical_notes.as_deref());
        let enrollment_type = clean_opt(row.enrollment_type.as_deref()).unwrap_or_else(|| "NEW".to_string());

        let existing_student_id: Option<String> = if let Some(ref mat) = matricule {
            tx.query_row(
                "SELECT id FROM students WHERE school_id = ?1 AND LOWER(TRIM(COALESCE(matricule, ''))) = LOWER(?2) LIMIT 1",
                rusqlite::params![school_id, mat],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
        } else {
            None
        }
        .or_else(|| {
            let bdate = birth_date.as_deref().unwrap_or("");
            tx.query_row(
                "SELECT id FROM students
                 WHERE school_id = ?1
                   AND LOWER(TRIM(last_name)) = LOWER(?2)
                   AND LOWER(TRIM(first_name)) = LOWER(?3)
                   AND COALESCE(TRIM(birth_date), '') = ?4
                 LIMIT 1",
                rusqlite::params![school_id, last_name, first_name, bdate],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        });

        let (student_id, student_was_created, student_was_updated) = if let Some(sid) = existing_student_id {
            if update_duplicates {
                tx.execute(
                    "UPDATE students SET
                        matricule = COALESCE(?1, matricule),
                        first_name = ?2,
                        last_name = ?3,
                        birth_date = COALESCE(?4, birth_date),
                        birth_place = COALESCE(?5, birth_place),
                        gender = COALESCE(?6, gender),
                        address = COALESCE(?7, address),
                        phone = COALESCE(?8, phone),
                        parent_name = COALESCE(?9, parent_name),
                        parent_phone = COALESCE(?10, parent_phone),
                        parent_email = COALESCE(?11, parent_email),
                        blood_type = COALESCE(?12, blood_type),
                        medical_notes = COALESCE(?13, medical_notes)
                     WHERE id = ?14 AND school_id = ?15",
                    rusqlite::params![
                        matricule,
                        first_name,
                        last_name,
                        birth_date,
                        birth_place,
                        gender,
                        address,
                        phone,
                        parent_name,
                        parent_phone,
                        parent_email,
                        blood_type,
                        medical_notes,
                        sid,
                        school_id
                    ],
                )
                .map_err(|e| format!("Erreur mise à jour élève : {}", e))?;
                enqueue_entity(&tx, "students", school_id, &sid);
                (sid, false, true)
            } else {
                (sid, false, false)
            }
        } else {
            let sid = uuid::Uuid::new_v4().to_string();
            let final_matricule = match matricule {
                Some(m) => m,
                None => next_student_matricule(&tx, school_id, &mut matricule_counter),
            };
            tx.execute(
                "INSERT INTO students (
                    id, school_id, first_name, last_name, birth_date, birth_place,
                    gender, matricule, address, phone, parent_name, parent_phone,
                    parent_email, blood_type, medical_notes, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                rusqlite::params![
                    sid,
                    school_id,
                    first_name,
                    last_name,
                    birth_date,
                    birth_place,
                    gender,
                    final_matricule,
                    address,
                    phone,
                    parent_name,
                    parent_phone,
                    parent_email,
                    blood_type,
                    medical_notes,
                    now
                ],
            )
            .map_err(|e| format!("Erreur création élève : {}", e))?;
            enqueue_entity(&tx, "students", school_id, &sid);
            (sid, true, false)
        };

        let existing_enrollment_id: Option<String> = tx
            .query_row(
                "SELECT id FROM enrollments WHERE school_id = ?1 AND academic_year_id = ?2 AND student_id = ?3 LIMIT 1",
                rusqlite::params![school_id, academic_year_id, student_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if let Some(enr_id) = existing_enrollment_id {
            if !update_duplicates {
                if !student_was_created && !student_was_updated {
                    report.skipped += 1;
                } else {
                    report.updated += 1;
                }
                continue;
            }
            tx.execute(
                "UPDATE enrollments SET class_id = ?1, enrollment_type = ?2, status = 'ACTIVE', updated_at = ?3
                 WHERE id = ?4 AND school_id = ?5",
                rusqlite::params![class_id, enrollment_type, now, enr_id, school_id],
            )
            .map_err(|e| format!("Erreur mise à jour inscription : {}", e))?;
            enqueue_entity(&tx, "enrollments", school_id, &enr_id);
            if student_was_created {
                report.created += 1;
            } else {
                report.updated += 1;
            }
        } else {
            let enr_id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO enrollments (id, school_id, academic_year_id, student_id, class_id, enrollment_type, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'ACTIVE', ?7, ?7)",
                rusqlite::params![
                    enr_id,
                    school_id,
                    academic_year_id,
                    student_id,
                    class_id,
                    enrollment_type,
                    now
                ],
            )
            .map_err(|e| format!("Erreur création inscription : {}", e))?;
            enqueue_entity(&tx, "enrollments", school_id, &enr_id);

            let hist_id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO enrollment_history (id, enrollment_id, student_id, academic_year_id, reason, changed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    hist_id,
                    enr_id,
                    student_id,
                    academic_year_id,
                    enrollment_type,
                    now
                ],
            )
            .map_err(|e| format!("Erreur création historique inscription : {}", e))?;

            let hist_payload = serde_json::json!({
                "id": hist_id,
                "enrollment_id": enr_id,
                "student_id": student_id,
                "academic_year_id": academic_year_id,
                "reason": enrollment_type,
                "changed_at": now
            });
            record_mutation(&tx, school_id, "enrollment_history", &hist_id, "INSERT", &hist_payload)?;

            report.enrollments_created += 1;
            if student_was_created {
                report.created += 1;
            } else {
                report.updated += 1;
            }
        }
    }

    tx.commit()
        .map_err(|e| format!("Erreur validation transaction import élèves : {}", e))?;

    Ok(report)
}

#[tauri::command]
pub fn import_students_batch(
    school_id: String,
    academic_year_id: String,
    rows: Vec<StudentImportRow>,
    duplicate_mode: String,
    state: State<'_, DbState>,
) -> Result<BatchImportReport, String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    import_students_batch_conn(&mut conn, &school_id, &academic_year_id, &rows, &duplicate_mode)
}

#[derive(Debug, Clone, Deserialize)]
pub struct FeeImportRow {
    pub row_number: usize,
    pub name: String,
    pub amount: i64,
    pub fee_type: Option<String>,
    pub applies_to: Option<String>,
    pub class_name: Option<String>,
    pub level: Option<String>,
    pub due_date: Option<String>,
    pub is_mandatory: Option<bool>,
}

pub fn import_fees_batch_conn(
    conn: &mut rusqlite::Connection,
    school_id: &str,
    academic_year_id: &str,
    rows: &[FeeImportRow],
    duplicate_mode: &str,
) -> Result<BatchImportReport, String> {
    crate::auth_guard::authorize(conn, school_id, &["DIRECTION", "COMPTABLE"])?;
    ensure_year_is_open(conn, school_id, academic_year_id)?;
    let update_duplicates = duplicate_mode.trim().eq_ignore_ascii_case("update");

    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Impossible de démarrer la transaction d'import tarifs : {}", e))?;

    let mut report = BatchImportReport::default();
    let now = chrono::Utc::now().to_rfc3339();

    for row in rows {
        let name = row.name.trim().to_string();
        if name.is_empty() {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label: "Ligne incomplète".to_string(),
                reason: "Libellé du tarif obligatoire.".to_string(),
            });
            continue;
        }
        if row.amount <= 0 {
            report.errors.push(ImportRowError {
                row_number: row.row_number,
                label: name,
                reason: "Le montant doit être supérieur à 0.".to_string(),
            });
            continue;
        }

        let raw_scope = row
            .applies_to
            .as_deref()
            .unwrap_or("ALL")
            .trim()
            .to_uppercase();
        let applies_to = match raw_scope.as_str() {
            "ALL" | "TOUS" | "TOUT" | "ECOLE" | "GENERAL" | "" => "ALL".to_string(),
            "CLASS" | "CLASSE" => "CLASS".to_string(),
            "LEVEL" | "NIVEAU" => "LEVEL".to_string(),
            other => {
                report.errors.push(ImportRowError {
                    row_number: row.row_number,
                    label: name,
                    reason: format!("Portée invalide ({}), attendu ALL, CLASS ou LEVEL.", other),
                });
                continue;
            }
        };

        let mut class_id: Option<String> = None;
        let mut level: Option<String> = None;

        if applies_to == "CLASS" {
            let Some(cname) = clean_opt(row.class_name.as_deref()) else {
                report.errors.push(ImportRowError {
                    row_number: row.row_number,
                    label: name,
                    reason: "Nom de classe requis lorsque Portée = CLASS.".to_string(),
                });
                continue;
            };
            let found_cid: Option<String> = tx
                .query_row(
                    "SELECT id FROM classes WHERE school_id = ?1 AND academic_year_id = ?2 AND LOWER(TRIM(name)) = LOWER(?3) LIMIT 1",
                    rusqlite::params![school_id, academic_year_id, cname],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some(cid) = found_cid else {
                report.errors.push(ImportRowError {
                    row_number: row.row_number,
                    label: name,
                    reason: format!("Classe introuvable pour cette année ({}).", cname),
                });
                continue;
            };
            class_id = Some(cid);
        } else if applies_to == "LEVEL" {
            let Some(lvl) = clean_opt(row.level.as_deref()) else {
                report.errors.push(ImportRowError {
                    row_number: row.row_number,
                    label: name,
                    reason: "Niveau requis lorsque Portée = LEVEL.".to_string(),
                });
                continue;
            };
            level = Some(lvl);
        }

        let fee_type = clean_opt(row.fee_type.as_deref())
            .map(|s| s.to_uppercase())
            .unwrap_or_else(|| "SCOLARITE".to_string());
        let due_date = clean_opt(row.due_date.as_deref());
        let is_mandatory = row.is_mandatory.unwrap_or(true);

        let existing_id: Option<String> = tx
            .query_row(
                "SELECT id FROM fee_structures
                 WHERE school_id = ?1
                   AND academic_year_id = ?2
                   AND LOWER(TRIM(name)) = LOWER(?3)
                   AND applies_to = ?4
                   AND COALESCE(class_id, '') = ?5
                   AND LOWER(TRIM(COALESCE(level, ''))) = LOWER(?6)
                 LIMIT 1",
                rusqlite::params![
                    school_id,
                    academic_year_id,
                    name,
                    applies_to,
                    class_id.as_deref().unwrap_or(""),
                    level.as_deref().unwrap_or("")
                ],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if let Some(eid) = existing_id {
            if !update_duplicates {
                report.skipped += 1;
                continue;
            }
            tx.execute(
                "UPDATE fee_structures SET amount = ?1, fee_type = ?2, due_date = ?3, is_mandatory = ?4, updated_at = ?5
                 WHERE id = ?6 AND school_id = ?7",
                rusqlite::params![row.amount, fee_type, due_date, is_mandatory, now, eid, school_id],
            )
            .map_err(|e| format!("Erreur mise à jour tarif : {}", e))?;
            enqueue_entity(&tx, "fee_structures", school_id, &eid);
            report.updated += 1;
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO fee_structures (
                    id, school_id, academic_year_id, name, amount, fee_type,
                    applies_to, class_id, level, due_date, is_mandatory, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
                rusqlite::params![
                    id,
                    school_id,
                    academic_year_id,
                    name,
                    row.amount,
                    fee_type,
                    applies_to,
                    class_id,
                    level,
                    due_date,
                    is_mandatory,
                    now
                ],
            )
            .map_err(|e| format!("Erreur création tarif : {}", e))?;
            enqueue_entity(&tx, "fee_structures", school_id, &id);
            report.created += 1;
        }
    }

    tx.commit()
        .map_err(|e| format!("Erreur validation transaction import tarifs : {}", e))?;

    Ok(report)
}

#[tauri::command]
pub fn import_fees_batch(
    school_id: String,
    academic_year_id: String,
    rows: Vec<FeeImportRow>,
    duplicate_mode: String,
    state: State<'_, DbState>,
) -> Result<BatchImportReport, String> {
    let mut conn = state
        .0
        .lock()
        .map_err(|_| "Impossible de verrouiller la base de données".to_string())?;
    import_fees_batch_conn(&mut conn, &school_id, &academic_year_id, &rows, &duplicate_mode)
}

// Les opérations Auth admin (création / suppression / liste / MAJ)
// passent par des Edge Functions Supabase authentifiées.
// La clé service_role ne doit jamais être lue par ce binaire.

#[cfg(test)]
mod purge_tests {
    use super::*;
    use rusqlite::Connection;

    fn setup_two_schools_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = OFF;
             CREATE TABLE schools (id TEXT PRIMARY KEY, name TEXT);
             CREATE TABLE academic_years (id TEXT PRIMARY KEY, school_id TEXT, name TEXT);
             CREATE TABLE classes (id TEXT PRIMARY KEY, school_id TEXT, name TEXT);
             CREATE TABLE students (id TEXT PRIMARY KEY, school_id TEXT, first_name TEXT);
             CREATE TABLE enrollments (id TEXT PRIMARY KEY, school_id TEXT, student_id TEXT);
             CREATE TABLE enrollment_history (id TEXT PRIMARY KEY, enrollment_id TEXT, status TEXT);
             CREATE TABLE users (id TEXT PRIMARY KEY, email TEXT, status TEXT DEFAULT 'ACTIVE');
             CREATE TABLE user_roles (id TEXT PRIMARY KEY, user_id TEXT, school_id TEXT, role_id TEXT);
             CREATE TABLE roles (id TEXT PRIMARY KEY, name TEXT);
             CREATE TABLE profiles (id TEXT PRIMARY KEY, user_id TEXT, school_id TEXT);

             INSERT INTO roles (id, name) VALUES ('r1', 'DIRECTION'), ('r2', 'SUPER_ADMIN');

             -- École 1 et ses données
             INSERT INTO schools (id, name) VALUES ('school-1', 'École Alpha');
             INSERT INTO academic_years (id, school_id, name) VALUES ('ay-1', 'school-1', '2025-2026');
             INSERT INTO classes (id, school_id, name) VALUES ('c-1', 'school-1', '6ème A');
             INSERT INTO students (id, school_id, first_name) VALUES ('s-1', 'school-1', 'Alice');
             INSERT INTO enrollments (id, school_id, student_id) VALUES ('e-1', 'school-1', 's-1');
             INSERT INTO enrollment_history (id, enrollment_id, status) VALUES ('eh-1', 'e-1', 'CONFIRME');
             INSERT INTO users (id, email) VALUES ('u-1', 'user1@alpha.com');
             INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-1', 'u-1', 'school-1', 'r1');
             INSERT INTO profiles (id, user_id, school_id) VALUES ('p-1', 'u-1', 'school-1');

             -- École 2 et ses données
             INSERT INTO schools (id, name) VALUES ('school-2', 'École Bêta');
             INSERT INTO academic_years (id, school_id, name) VALUES ('ay-2', 'school-2', '2025-2026');
             INSERT INTO classes (id, school_id, name) VALUES ('c-2', 'school-2', '5ème B');
             INSERT INTO students (id, school_id, first_name) VALUES ('s-2', 'school-2', 'Bob');
             INSERT INTO enrollments (id, school_id, student_id) VALUES ('e-2', 'school-2', 's-2');
             INSERT INTO enrollment_history (id, enrollment_id, status) VALUES ('eh-2', 'e-2', 'CONFIRME');
             INSERT INTO users (id, email) VALUES ('u-2', 'user2@beta.com');
             INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-2', 'u-2', 'school-2', 'r1');
             INSERT INTO profiles (id, user_id, school_id) VALUES ('p-2', 'u-2', 'school-2');
            "
        ).unwrap();
        conn
    }

    #[test]
    fn test_purge_school_success_and_isolation() {
        let mut conn = setup_two_schools_db();

        // Purge de school-1
        let res = purge_school_data(&mut conn, "school-1");
        assert!(res.is_ok(), "La purge doit réussir: {:?}", res.err());

        // Vérifier que school-1 et ses données sont supprimées
        let s1_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schools WHERE id = 'school-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s1_count, 0);
        let s1_students: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM students WHERE school_id = 'school-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s1_students, 0);
        let s1_classes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM classes WHERE school_id = 'school-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s1_classes, 0);
        let s1_history: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM enrollment_history WHERE id = 'eh-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s1_history, 0);
        let s1_users: i64 = conn
            .query_row("SELECT COUNT(*) FROM users WHERE id = 'u-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(s1_users, 0);

        // Vérifier que school-2 et ses données restent STRICTEMENT intactes
        let s2_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schools WHERE id = 'school-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s2_count, 1);
        let s2_students: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM students WHERE school_id = 'school-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s2_students, 1);
        let s2_classes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM classes WHERE school_id = 'school-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s2_classes, 1);
        let s2_history: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM enrollment_history WHERE id = 'eh-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s2_history, 1);
        let s2_users: i64 = conn
            .query_row("SELECT COUNT(*) FROM users WHERE id = 'u-2'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(s2_users, 1);
    }

    #[test]
    fn test_purge_sql_injection_attempts_are_blocked() {
        let mut conn = setup_two_schools_db();

        let malicious_payloads = [
            "school-1' OR '1'='1",
            "school-1'; DROP TABLE students; --",
            "' OR 1=1 --",
            "school-1' UNION SELECT * FROM users --",
            "school-1\" OR \"1\"=\"1",
            "school-1\0evil",
        ];

        for payload in &malicious_payloads {
            let res = purge_school_data(&mut conn, payload);
            assert!(
                res.is_err(),
                "Le payload malveillant '{}' doit être rejeté par validate_school_id",
                payload
            );
        }

        // Vérifier qu'absolument AUCUNE donnée n'a été altérée
        let s1_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schools WHERE id = 'school-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s1_count, 1, "school-1 doit être intact");
        let s2_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schools WHERE id = 'school-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s2_count, 1, "school-2 doit être intact");
        let students_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM students", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            students_count, 2,
            "La table students ne doit pas avoir été vidée ni altérée"
        );
    }

    #[test]
    fn test_purge_empty_school_id_is_rejected() {
        let mut conn = setup_two_schools_db();
        assert!(purge_school_data(&mut conn, "").is_err());
        assert!(purge_school_data(&mut conn, "   ").is_err());
    }

    #[test]
    fn test_purge_invalid_mutations_preserves_all_valid_types_and_removes_unknown() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE pending_mutations (
                id TEXT PRIMARY KEY,
                school_id TEXT NOT NULL,
                entity_type TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                operation TEXT NOT NULL,
                payload TEXT NOT NULL,
                status TEXT NOT NULL
            );",
        )
        .unwrap();

        // 1. Insérer une mutation pour chaque type valide
        for (i, valid_type) in VALID_SYNC_ENTITY_TYPES.iter().enumerate() {
            conn.execute(
                "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
                 VALUES (?1, 'school-1', ?2, ?3, 'UPSERT', '{}', 'PENDING')",
                rusqlite::params![format!("valid-mut-{}", i), valid_type, format!("entity-{}", i)],
            ).unwrap();
        }

        // 2. Insérer plusieurs mutations de types inconnus / invalides,
        // incluant l'ancienne dénomination mal nommée "school"
        let invalid_types = [
            "unknown_entity",
            "temporary_table",
            "corrupted_junk",
            "malicious_attempt",
            "random_string_123",
            "school", // Vestige mal nommé : doit être impérativement purgé
        ];
        for (i, invalid_type) in invalid_types.iter().enumerate() {
            conn.execute(
                "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
                 VALUES (?1, 'school-1', ?2, ?3, 'UPSERT', '{}', 'PENDING')",
                rusqlite::params![format!("invalid-mut-{}", i), invalid_type, format!("inv-entity-{}", i)],
            ).unwrap();
        }

        let total_before: i64 = conn
            .query_row("SELECT COUNT(*) FROM pending_mutations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            total_before as usize,
            VALID_SYNC_ENTITY_TYPES.len() + invalid_types.len()
        );

        // 3. Exécuter la purge globale
        let deleted = purge_invalid_mutations_conn(&conn, None).expect("La purge doit réussir");
        assert_eq!(
            deleted,
            invalid_types.len(),
            "Doit supprimer exactement le nombre de mutations invalides"
        );

        let total_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM pending_mutations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            total_after as usize,
            VALID_SYNC_ENTITY_TYPES.len(),
            "Toutes les mutations valides doivent être conservées"
        );

        // 4. Vérifier individuellement que CHAQUE type valide est encore présent
        for valid_type in VALID_SYNC_ENTITY_TYPES.iter() {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM pending_mutations WHERE entity_type = ?1",
                    rusqlite::params![valid_type],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                count, 1,
                "L'entité valide '{}' doit être impérativement conservée",
                valid_type
            );
        }

        // 5. Vérifier spécifiquement les modules critiques mentionnés dans la consigne :
        // personnel, paiements, frais, pédagogique, bibliothèque
        let critical_modules = [
            "schools",
            "staff",
            "fee_structures",
            "payments",
            "subjects",
            "grade_types",
            "grading_periods",
            "class_subjects",
            "teacher_assignments",
            "grades",
            "sections",
            "levels",
            "series",
            "library_categories",
            "library_books",
            "library_copies",
            "library_readers",
            "library_loans",
            "library_returns",
            "library_penalties",
            "library_reservations",
        ];
        for mod_name in &critical_modules {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM pending_mutations WHERE entity_type = ?1",
                    rusqlite::params![mod_name],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                count, 1,
                "Le module critique '{}' doit être conservé dans la file",
                mod_name
            );
        }

        // 6. Vérifier qu'aucun type invalide ne subsiste (notamment "school")
        for invalid_type in &invalid_types {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM pending_mutations WHERE entity_type = ?1",
                    rusqlite::params![invalid_type],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                count, 0,
                "L'entité invalide '{}' doit avoir été purgée",
                invalid_type
            );
        }
    }

    #[test]
    fn test_purge_invalid_mutations_scoped_to_school() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE pending_mutations (
                id TEXT PRIMARY KEY,
                school_id TEXT NOT NULL,
                entity_type TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                operation TEXT NOT NULL,
                payload TEXT NOT NULL,
                status TEXT NOT NULL
            );",
        )
        .unwrap();

        // 1. Mutations valides pour school-1 et school-2
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
             VALUES ('m-valid-1', 'school-1', 'students', 'st-1', 'UPSERT', '{}', 'PENDING')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
             VALUES ('m-valid-2', 'school-2', 'students', 'st-2', 'UPSERT', '{}', 'PENDING')",
            [],
        ).unwrap();

        // 2. Mutations invalides pour school-1 et school-2
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
             VALUES ('m-inv-1', 'school-1', 'bad_entity_1', 'e-1', 'UPSERT', '{}', 'PENDING')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO pending_mutations (id, school_id, entity_type, entity_id, operation, payload, status)
             VALUES ('m-inv-2', 'school-2', 'bad_entity_2', 'e-2', 'UPSERT', '{}', 'PENDING')",
            [],
        ).unwrap();

        // 3. Purge ciblée sur school-1 uniquement
        let deleted = purge_invalid_mutations_conn(&conn, Some("school-1")).unwrap();
        assert_eq!(
            deleted, 1,
            "Seule l'entité invalide de school-1 doit être supprimée"
        );

        // 4. Vérifier que school-1 n'a plus l'invalide mais conserve sa valide
        let s1_valid: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations WHERE id = 'm-valid-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s1_valid, 1, "La mutation valide de school-1 doit subsister");
        let s1_inv: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations WHERE id = 'm-inv-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            s1_inv, 0,
            "La mutation invalide de school-1 doit être purgée"
        );

        // 5. Vérifier que school-2 reste complètement intacte (isolation)
        let s2_valid: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations WHERE id = 'm-valid-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(s2_valid, 1, "La mutation valide de school-2 doit subsister");
        let s2_inv: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations WHERE id = 'm-inv-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            s2_inv, 1,
            "La mutation de school-2 ne doit pas avoir été touchée par la purge de school-1"
        );
    }

    #[test]
    fn test_purge_invalid_mutations_coherence_with_remote_columns_and_dependency_order() {
        // "school" au singulier ne doit JAMAIS figurer dans VALID_SYNC_ENTITY_TYPES (le nom réel est "schools")
        assert!(
            !VALID_SYNC_ENTITY_TYPES.contains(&"school"),
            "Le nom mal formé 'school' ne doit pas figurer dans VALID_SYNC_ENTITY_TYPES"
        );

        // Toutes les tables déclarées dans REMOTE_COLUMNS doivent être présentes dans VALID_SYNC_ENTITY_TYPES
        for (table, _) in REMOTE_COLUMNS.iter() {
            assert!(
                VALID_SYNC_ENTITY_TYPES.contains(table),
                "La table '{}' présente dans REMOTE_COLUMNS doit figurer dans VALID_SYNC_ENTITY_TYPES",
                table
            );
        }

        // Toutes les tables déclarées dans DEPENDENCY_ORDER doivent être présentes dans VALID_SYNC_ENTITY_TYPES
        for (table, _) in crate::sync::DEPENDENCY_ORDER.iter() {
            assert!(
                VALID_SYNC_ENTITY_TYPES.contains(table),
                "La table '{}' présente dans DEPENDENCY_ORDER doit figurer dans VALID_SYNC_ENTITY_TYPES",
                table
            );
        }

        // Cohérence bidirectionnelle : chaque type déclaré valide doit être recensé dans REMOTE_COLUMNS ou DEPENDENCY_ORDER
        for table in VALID_SYNC_ENTITY_TYPES.iter() {
            let in_remote = REMOTE_COLUMNS.iter().any(|(t, _)| t == table);
            let in_deps = crate::sync::DEPENDENCY_ORDER
                .iter()
                .any(|(t, _)| t == table);
            assert!(
                in_remote || in_deps,
                "L'entité '{}' dans VALID_SYNC_ENTITY_TYPES doit être déclarée dans REMOTE_COLUMNS ou DEPENDENCY_ORDER",
                table
            );
        }
    }

    #[test]
    fn test_purge_invalid_mutations_super_admin_required() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_two_schools_db();

        // 1. Appel sans session -> rejeté
        crate::auth_guard::clear_session();
        let res_anon = crate::auth_guard::require_super_admin(&conn);
        assert!(
            res_anon.is_err(),
            "Un appel non authentifié doit être rejeté"
        );

        // 2. Appel avec rôle DIRECTION -> rejeté
        crate::auth_guard::establish_local_session(&conn, "u-1", "school-1").unwrap();
        let res_dir = crate::auth_guard::require_super_admin(&conn);
        assert!(
            res_dir.is_err(),
            "Un utilisateur DIRECTION doit être rejeté"
        );
        assert!(
            res_dir.unwrap_err().contains("Super Administrateur"),
            "Le message d'erreur doit indiquer que le rôle Super Administrateur est requis"
        );

        // 3. Appel avec rôle SUPER_ADMIN -> autorisé
        conn.execute(
            "INSERT INTO users (id, email) VALUES ('u-sa', 'sa@orion.com')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-sa', 'u-sa', 'school-1', 'r2')",
            [],
        ).unwrap();
        crate::auth_guard::establish_local_session(&conn, "u-sa", "school-1").unwrap();
        let res_sa = crate::auth_guard::require_super_admin(&conn);
        assert!(res_sa.is_ok(), "Le Super Administrateur doit être autorisé");
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    use rusqlite::Connection;

    fn seed_active_test_license(conn: &Connection, school_id: &str) {
        crate::commands::set_test_license_public_key_pem(Some(
            crate::test_keys::TEST_RSA_PUBLIC_KEY_A,
        ));
        crate::commands::set_test_device_identifier(Some("device-test"));
        let now = chrono::Utc::now();
        let starts = (now - chrono::Duration::days(1)).to_rfc3339();
        let expires = (now + chrono::Duration::days(30)).to_rfc3339();
        let iat = now.timestamp();
        let exp = iat + 7 * 24 * 60 * 60;
        let lic_id = format!("lic-{}", school_id);
        let lic_key = format!("ORION-TEST-{}", school_id);
        let claims = crate::commands::LicenseClaims {
            iss: "orion-license".to_string(),
            sub: lic_id.clone(),
            license_id: lic_id.clone(),
            school_id: school_id.to_string(),
            license_key: lic_key.clone(),
            status: "ACTIVE".to_string(),
            starts_at: Some(starts.clone()),
            expires_at: Some(expires.clone()),
            is_current: true,
            max_devices: 5,
            device_id: "11111111-1111-4111-8111-111111111111".to_string(),
            device_identifier: "device-test".to_string(),
            jti: Some("jti-test".to_string()),
            iat,
            exp,
        };
        let header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
        let key = jsonwebtoken::EncodingKey::from_rsa_pem(
            crate::test_keys::TEST_RSA_PRIVATE_KEY_A.as_bytes(),
        )
        .unwrap();
        let token = jsonwebtoken::encode(&header, &claims, &key).unwrap();
        conn.execute(
            "INSERT INTO licenses
             (id, school_id, license_key, status, starts_at, expires_at, max_devices, is_current, signed_token)
             VALUES (?1, ?2, ?3, 'ACTIVE', ?4, ?5, 5, 1, ?6)",
            rusqlite::params![lic_id, school_id, lic_key, starts, expires, token],
        )
        .unwrap();
    }

    fn setup_transfer_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&conn).unwrap();

        conn.execute_batch(
            "INSERT INTO schools (id, name) VALUES
                ('school-1', 'École Alpha'),
                ('school-2', 'École Bêta');
             INSERT INTO academic_years (id, school_id, name, status) VALUES
                ('ay-1', 'school-1', '2025-2026', 'OPEN'),
                ('ay-other', 'school-1', '2026-2027', 'OPEN'),
                ('ay-closed', 'school-1', '2024-2025', 'CLOSED'),
                ('ay-2', 'school-2', '2025-2026', 'OPEN');
             INSERT INTO classes (id, school_id, academic_year_id, name) VALUES
                ('class-old', 'school-1', 'ay-1', '6ème A'),
                ('class-new', 'school-1', 'ay-1', '6ème B'),
                ('class-other-year', 'school-1', 'ay-other', '5ème A'),
                ('class-closed-year', 'school-1', 'ay-closed', '4ème A'),
                ('class-other-school', 'school-2', 'ay-2', '6ème B');
             INSERT INTO students (id, school_id, first_name, last_name) VALUES
                ('student-1', 'school-1', 'Alice', 'Martin'),
                ('student-2', 'school-2', 'Bob', 'Durand');
             INSERT INTO enrollments (id, school_id, academic_year_id, student_id, class_id, enrollment_type) VALUES
                ('enr-1', 'school-1', 'ay-1', 'student-1', 'class-old', 'INITIAL'),
                ('enr-closed', 'school-1', 'ay-closed', 'student-1', 'class-closed-year', 'INITIAL'),
                ('enr-2', 'school-2', 'ay-2', 'student-2', 'class-other-school', 'INITIAL');"
        )
        .unwrap();
        seed_active_test_license(&conn, "school-1");
        conn
    }

    fn add_user(conn: &Connection, id: &str, school_id: &str, roles: &[&str]) {
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES (?1, ?2, 'ACTIVE')",
            rusqlite::params![id, format!("{id}@orion.test")],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO profiles (id, user_id, school_id, first_name, last_name)
             VALUES (?1, ?2, ?3, 'Test', 'Utilisateur')",
            rusqlite::params![format!("profile-{id}"), id, school_id],
        )
        .unwrap();
        for role in roles {
            let role_id: String = conn
                .query_row(
                    "SELECT id FROM roles WHERE name = ?1",
                    rusqlite::params![role],
                    |row| row.get(0),
                )
                .unwrap();
            conn.execute(
                "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![uuid::Uuid::new_v4().to_string(), id, school_id, role_id],
            )
            .unwrap();
        }
    }

    fn start_session(conn: &Connection, user_id: &str, school_id: &str) {
        crate::auth_guard::clear_session();
        crate::auth_guard::establish_local_session(conn, user_id, school_id).unwrap();
    }

    fn audit_count(conn: &Connection, action: &str) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM audit_logs WHERE action = ?1",
            rusqlite::params![action],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn enrollment_class(conn: &Connection, enrollment_id: &str) -> Option<String> {
        conn.query_row(
            "SELECT class_id FROM enrollments WHERE id = ?1",
            rusqlite::params![enrollment_id],
            |row| row.get(0),
        )
        .unwrap()
    }

    #[test]
    fn test_direction_can_transfer_and_transfer_is_audited_and_enqueued() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_transfer_db();
        add_user(&conn, "dir", "school-1", &["DIRECTION"]);
        start_session(&conn, "dir", "school-1");

        transfer_class_within_year_conn(&mut conn, "enr-1", Some("class-new")).unwrap();

        let (class_id, enrollment_type, previous_class_id): (Option<String>, String, Option<String>) = conn
            .query_row(
                "SELECT class_id, enrollment_type, previous_class_id FROM enrollments WHERE id = 'enr-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(class_id.as_deref(), Some("class-new"));
        assert_eq!(enrollment_type, "TRANSFER_CLASS");
        assert_eq!(previous_class_id.as_deref(), Some("class-old"));
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS"), 1);
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS_DENIED"), 0);

        let pending: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations
                 WHERE entity_type = 'enrollments' AND entity_id = 'enr-1' AND operation = 'UPSERT'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(pending, 1);

        let history: (Option<String>, Option<String>, String) = conn
            .query_row(
                "SELECT from_class_id, to_class_id, changed_by FROM enrollment_history
                 WHERE enrollment_id = 'enr-1' AND reason LIKE 'TRANSFER_CLASS:%'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(history.0.as_deref(), Some("class-old"));
        assert_eq!(history.1.as_deref(), Some("class-new"));
        assert_eq!(history.2, "dir");
    }

    #[test]
    fn test_secretary_can_transfer() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_transfer_db();
        add_user(&conn, "sec", "school-1", &["SECRETAIRE"]);
        start_session(&conn, "sec", "school-1");

        transfer_class_within_year_conn(&mut conn, "enr-1", Some("class-new")).unwrap();

        assert_eq!(
            enrollment_class(&conn, "enr-1").as_deref(),
            Some("class-new")
        );
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS"), 1);
    }

    #[test]
    fn test_professor_transfer_rejected_and_audited() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_transfer_db();
        add_user(&conn, "prof", "school-1", &["PROFESSEUR"]);
        start_session(&conn, "prof", "school-1");

        let err =
            transfer_class_within_year_conn(&mut conn, "enr-1", Some("class-new")).unwrap_err();

        assert!(err.contains("DIRECTION"), "erreur inattendue: {err}");
        assert_eq!(
            enrollment_class(&conn, "enr-1").as_deref(),
            Some("class-old")
        );
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS_DENIED"), 1);
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS"), 0);
    }

    #[test]
    fn test_anonymous_transfer_rejected_and_audited() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_transfer_db();
        crate::auth_guard::clear_session();

        let err =
            transfer_class_within_year_conn(&mut conn, "enr-1", Some("class-new")).unwrap_err();

        assert!(err.contains("Non authentifié"), "erreur inattendue: {err}");
        assert_eq!(
            enrollment_class(&conn, "enr-1").as_deref(),
            Some("class-old")
        );
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS_DENIED"), 1);
    }

    #[test]
    fn test_cross_school_enrollment_transfer_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_transfer_db();
        add_user(&conn, "dir", "school-1", &["DIRECTION"]);
        start_session(&conn, "dir", "school-1");

        let err =
            transfer_class_within_year_conn(&mut conn, "enr-2", Some("class-new")).unwrap_err();

        assert!(err.contains("établissement"), "erreur inattendue: {err}");
        assert_eq!(
            enrollment_class(&conn, "enr-2").as_deref(),
            Some("class-other-school")
        );
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS_DENIED"), 1);
    }

    #[test]
    fn test_target_class_from_another_school_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_transfer_db();
        add_user(&conn, "dir", "school-1", &["DIRECTION"]);
        start_session(&conn, "dir", "school-1");

        let err = transfer_class_within_year_conn(&mut conn, "enr-1", Some("class-other-school"))
            .unwrap_err();

        assert!(
            err.contains("Classe introuvable"),
            "erreur inattendue: {err}"
        );
        assert_eq!(
            enrollment_class(&conn, "enr-1").as_deref(),
            Some("class-old")
        );
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS_DENIED"), 1);
    }

    #[test]
    fn test_target_class_from_another_year_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_transfer_db();
        add_user(&conn, "dir", "school-1", &["DIRECTION"]);
        start_session(&conn, "dir", "school-1");

        let err = transfer_class_within_year_conn(&mut conn, "enr-1", Some("class-other-year"))
            .unwrap_err();

        assert!(err.contains("même année"), "erreur inattendue: {err}");
        assert_eq!(
            enrollment_class(&conn, "enr-1").as_deref(),
            Some("class-old")
        );
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS_DENIED"), 1);
    }

    #[test]
    fn test_closed_year_transfer_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_transfer_db();
        add_user(&conn, "dir", "school-1", &["DIRECTION"]);
        start_session(&conn, "dir", "school-1");

        let err = transfer_class_within_year_conn(&mut conn, "enr-closed", Some("class-new"))
            .unwrap_err();

        assert!(err.contains("clôturée"), "erreur inattendue: {err}");
        assert_eq!(
            enrollment_class(&conn, "enr-closed").as_deref(),
            Some("class-closed-year")
        );
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS_DENIED"), 1);
    }

    #[test]
    fn test_super_admin_without_pedagogical_role_transfer_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_transfer_db();
        add_user(&conn, "sa", "school-1", &["SUPER_ADMIN"]);
        start_session(&conn, "sa", "school-1");

        let err =
            transfer_class_within_year_conn(&mut conn, "enr-1", Some("class-new")).unwrap_err();

        assert!(err.contains("DIRECTION"), "erreur inattendue: {err}");
        assert_eq!(
            enrollment_class(&conn, "enr-1").as_deref(),
            Some("class-old")
        );
        assert_eq!(audit_count(&conn, "TRANSFER_CLASS_DENIED"), 1);
    }
}

#[cfg(test)]
mod auth_tests {
    use super::*;
    use rusqlite::Connection;

    fn setup_test_auth_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&conn).unwrap();
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-1', 'École de test')",
            [],
        )
        .unwrap();
        crate::commands::set_test_license_public_key_pem(Some(
            crate::test_keys::TEST_RSA_PUBLIC_KEY_A,
        ));
        crate::commands::set_test_device_identifier(Some("device-test"));
        let now = chrono::Utc::now();
        let starts = (now - chrono::Duration::days(1)).to_rfc3339();
        let expires = (now + chrono::Duration::days(30)).to_rfc3339();
        let iat = now.timestamp();
        let exp = iat + 7 * 24 * 60 * 60;
        let claims = crate::commands::LicenseClaims {
            iss: "orion-license".to_string(),
            sub: "lic-school-1".to_string(),
            license_id: "lic-school-1".to_string(),
            school_id: "school-1".to_string(),
            license_key: "ORION-TEST-SCHOOL1".to_string(),
            status: "ACTIVE".to_string(),
            starts_at: Some(starts.clone()),
            expires_at: Some(expires.clone()),
            is_current: true,
            max_devices: 5,
            device_id: "11111111-1111-4111-8111-111111111111".to_string(),
            device_identifier: "device-test".to_string(),
            jti: Some("jti-test".to_string()),
            iat,
            exp,
        };
        let header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
        let key = jsonwebtoken::EncodingKey::from_rsa_pem(
            crate::test_keys::TEST_RSA_PRIVATE_KEY_A.as_bytes(),
        )
        .unwrap();
        let token = jsonwebtoken::encode(&header, &claims, &key).unwrap();
        conn.execute(
            "INSERT INTO licenses (id, school_id, license_key, status, starts_at, expires_at, max_devices, is_current, signed_token)
             VALUES ('lic-school-1', 'school-1', 'ORION-TEST-SCHOOL1', 'ACTIVE', ?1, ?2, 5, 1, ?3)",
            rusqlite::params![starts, expires, token],
        ).unwrap();
        conn
    }

    fn insert_check_role_user(
        conn: &Connection,
        id: &str,
        school_id: &str,
        status: &str,
        profile_deleted: bool,
    ) {
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES (?1, ?2, ?3)",
            rusqlite::params![id, format!("{id}@orion.test"), status],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO profiles (id, user_id, school_id, first_name, last_name, deleted_at)
             VALUES (?1, ?2, ?3, 'Test', 'Utilisateur', ?4)",
            rusqlite::params![
                format!("profile-{id}"),
                id,
                school_id,
                if profile_deleted {
                    Some("2026-01-01 00:00:00")
                } else {
                    None
                }
            ],
        )
        .unwrap();
    }

    fn grant_check_role(conn: &Connection, user_id: &str, school_id: &str, role_name: &str) {
        let role_id: String = conn
            .query_row(
                "SELECT id FROM roles WHERE name = ?1",
                rusqlite::params![role_name],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![
                uuid::Uuid::new_v4().to_string(),
                user_id,
                school_id,
                role_id
            ],
        )
        .unwrap();
    }

    #[test]
    fn test_super_admin_individual_password_login() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_test_auth_db();
        let hashed = bcrypt::hash("PersonalPassword2026!", bcrypt::DEFAULT_COST).unwrap();

        conn.execute(
            "INSERT INTO users (id, email, username, password_hash, status) VALUES ('u-sa', 'superadmin@orion.app', 'SuperAdmin', ?1, 'ACTIVE')",
            rusqlite::params![hashed],
        ).unwrap();

        let sa_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'SUPER_ADMIN'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-sa', 'u-sa', 'school-1', ?1)",
            rusqlite::params![sa_role_id],
        ).unwrap();

        // 1. Connexion réussie avec mot de passe individuel via username
        let profile =
            login_local_conn(&conn, "SuperAdmin", "PersonalPassword2026!", "school-1").unwrap();
        assert_eq!(profile.user_id, "u-sa");
        assert_eq!(profile.role_name, Some("SUPER_ADMIN".to_string()));

        // Connexion réussie via email
        let profile_email = login_local_conn(
            &conn,
            "superadmin@orion.app",
            "PersonalPassword2026!",
            "school-1",
        )
        .unwrap();
        assert_eq!(profile_email.user_id, "u-sa");

        // 2. Échec avec l'ancien mot de passe maître (rejeté car aucun mot de passe maître n'existe)
        let err_master = login_local_conn(&conn, "SuperAdmin", "@admin@//10", "school-1");
        assert!(
            err_master.is_err(),
            "L'ancien mot de passe maître doit être rejeté"
        );

        // 3. Échec avec un mauvais mot de passe
        let err_wrong = login_local_conn(&conn, "SuperAdmin", "WrongPassword", "school-1");
        assert!(
            err_wrong.is_err(),
            "Un mauvais mot de passe doit être rejeté"
        );

        // 4. Tentative avec 'Admin' sans compte correspondant échoue
        let err_unknown = login_local_conn(&conn, "Admin", "@admin@//10", "school-1");
        assert!(
            err_unknown.is_err(),
            "Un identifiant inexistant doit être rejeté"
        );
    }

    #[test]
    fn test_user_without_password_hash_cannot_login() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, username, password_hash, status) VALUES ('u-sa2', 'sa2@orion.app', 'sa2', NULL, 'ACTIVE')",
            [],
        ).unwrap();

        let sa_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'SUPER_ADMIN'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-sa2', 'u-sa2', 'school-1', ?1)",
            rusqlite::params![sa_role_id],
        ).unwrap();

        let res = login_local_conn(&conn, "sa2", "AnyPassword", "school-1");
        assert!(
            res.is_err(),
            "Un compte sans hash de mot de passe ne doit pas pouvoir se connecter"
        );
    }

    #[test]
    fn test_standard_user_cannot_get_super_admin_role() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_test_auth_db();
        let hashed = bcrypt::hash("UserPassword123!", bcrypt::DEFAULT_COST).unwrap();

        conn.execute(
            "INSERT INTO users (id, email, username, password_hash, status) VALUES ('u-std', 'user@school.com', 'stduser', ?1, 'ACTIVE')",
            rusqlite::params![hashed],
        ).unwrap();

        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-std', 'u-std', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();
        conn.execute(
            "INSERT INTO profiles (id, user_id, school_id, first_name, last_name) VALUES ('p-std', 'u-std', 'school-1', 'Standard', 'User')",
            [],
        ).unwrap();

        let profile = login_local_conn(&conn, "stduser", "UserPassword123!", "school-1").unwrap();
        assert_eq!(profile.role_name, Some("DIRECTION".to_string()));
        assert_ne!(profile.role_name, Some("SUPER_ADMIN".to_string()));
    }

    #[test]
    fn test_login_rejects_other_school() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_test_auth_db();
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-2', 'Autre école')",
            [],
        )
        .unwrap();
        let hashed = bcrypt::hash("UserPassword123!", bcrypt::DEFAULT_COST).unwrap();
        conn.execute(
            "INSERT INTO users (id, email, username, password_hash, status) VALUES ('u-std', 'user@school.com', 'stduser', ?1, 'ACTIVE')",
            rusqlite::params![hashed],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-std', 'u-std', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();

        let wrong = login_local_conn(&conn, "stduser", "UserPassword123!", "school-2");
        assert!(
            wrong.is_err(),
            "Un compte de l'école 1 ne doit pas ouvrir de session sur l'école 2"
        );

        let missing = login_local_conn(&conn, "stduser", "UserPassword123!", "");
        assert!(
            missing.is_err(),
            "Un établissement vide ne doit pas retomber sur school-1"
        );

        let ok = login_local_conn(&conn, "stduser", "UserPassword123!", "school-1").unwrap();
        assert_eq!(ok.school_id, "school-1");
    }

    #[test]
    fn test_staff_enqueue_mutation_and_boolean_serialization() {
        let conn = setup_test_auth_db();
        // S'assurer que les tables staff et pending_mutations existent
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS staff (
                id TEXT PRIMARY KEY,
                school_id TEXT NOT NULL,
                nom TEXT NOT NULL,
                prenoms TEXT NOT NULL,
                est_prof_principal INTEGER NOT NULL DEFAULT 0,
                est_responsable_classe INTEGER NOT NULL DEFAULT 0,
                est_actif INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS pending_mutations (
                id TEXT PRIMARY KEY,
                school_id TEXT NOT NULL,
                entity_type TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                operation TEXT NOT NULL,
                payload TEXT NOT NULL,
                status TEXT NOT NULL,
                attempt_count INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            );",
        )
        .unwrap();

        conn.execute(
            "INSERT INTO staff (id, school_id, nom, prenoms, est_prof_principal, est_responsable_classe, est_actif, created_at, updated_at)
             VALUES ('staff-test-sync', 'school-1', 'Diallo', 'Mamadou', 1, 0, 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [],
        ).unwrap();

        enqueue_entity(&conn, "staff", "school-1", "staff-test-sync");

        let (entity_type, payload_str): (String, String) = conn.query_row(
            "SELECT entity_type, payload FROM pending_mutations WHERE entity_id = 'staff-test-sync'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?))
        ).expect("La mutation staff doit être enregistrée dans pending_mutations");

        assert_eq!(entity_type, "staff");
        let payload: serde_json::Value = serde_json::from_str(&payload_str).unwrap();
        assert_eq!(payload["nom"], "Diallo");
        assert_eq!(payload["prenoms"], "Mamadou");
        // Les colonnes booléennes doivent être sérialisées en JSON booleans (true/false) pour PostgREST
        assert_eq!(payload["est_prof_principal"], true);
        assert_eq!(payload["est_responsable_classe"], false);
        assert_eq!(payload["est_actif"], true);
    }

    #[test]
    fn test_set_local_user_role_anonymous_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-target-1', 'target@school.com', 'ACTIVE')",
            [],
        ).unwrap();

        // 1. Appel sans session pour rôle DIRECTION -> doit être rejeté
        let res_dir = set_local_user_role_conn(&conn, "u-target-1", "school-1", "DIRECTION");
        assert!(
            res_dir.is_err(),
            "Un appel anonyme ne doit pas pouvoir attribuer DIRECTION"
        );
        assert!(res_dir.unwrap_err().contains("session non authentifiée"));

        // 2. Appel sans session pour rôle SUPER_ADMIN -> doit également être rejeté
        let res_sa = set_local_user_role_conn(&conn, "u-target-1", "school-1", "SUPER_ADMIN");
        assert!(
            res_sa.is_err(),
            "Un appel anonyme ne doit pas pouvoir attribuer SUPER_ADMIN"
        );
        assert!(res_sa.unwrap_err().contains("session non authentifiée"));
    }

    #[test]
    fn test_set_local_user_role_standard_user_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_test_auth_db();

        // Créer un utilisateur cible
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-target-2', 'target2@school.com', 'ACTIVE')",
            [],
        ).unwrap();

        // Créer un utilisateur appelant avec rôle PROFESSEUR
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-caller-prof', 'prof@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let prof_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'PROFESSEUR'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-prof-caller', 'u-caller-prof', 'school-1', ?1)",
            rusqlite::params![prof_role_id],
        ).unwrap();

        // Établir session professeur
        crate::auth_guard::establish_local_session(&conn, "u-caller-prof", "school-1").unwrap();

        // Le professeur ne peut pas s'auto-promouvoir DIRECTION
        let res_self_dir =
            set_local_user_role_conn(&conn, "u-caller-prof", "school-1", "DIRECTION");
        assert!(
            res_self_dir.is_err(),
            "Un professeur ne doit pas pouvoir s'auto-promouvoir DIRECTION"
        );

        // Le professeur ne peut pas promouvoir un autre utilisateur DIRECTION
        let res_other_dir = set_local_user_role_conn(&conn, "u-target-2", "school-1", "DIRECTION");
        assert!(
            res_other_dir.is_err(),
            "Un professeur ne doit pas pouvoir attribuer DIRECTION à autrui"
        );

        // Le professeur ne peut pas s'auto-promouvoir SUPER_ADMIN
        let res_sa = set_local_user_role_conn(&conn, "u-caller-prof", "school-1", "SUPER_ADMIN");
        assert!(
            res_sa.is_err(),
            "Un professeur ne doit pas pouvoir s'auto-promouvoir SUPER_ADMIN"
        );
    }

    #[test]
    fn test_set_local_user_role_direction_cannot_assign_super_admin() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-target-3', 'target3@school.com', 'ACTIVE')",
            [],
        ).unwrap();

        // Créer session DIRECTION
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-caller-dir', 'dir@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-dir-caller', 'u-caller-dir', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-caller-dir", "school-1").unwrap();

        // La direction ne peut JAMAIS attribuer le rôle SUPER_ADMIN
        let res = set_local_user_role_conn(&conn, "u-target-3", "school-1", "SUPER_ADMIN");
        assert!(
            res.is_err(),
            "La direction ne doit pas pouvoir attribuer le rôle SUPER_ADMIN"
        );
        assert!(res.unwrap_err().contains("seul un Super Administrateur"));
    }

    #[test]
    fn test_set_local_user_role_direction_cross_school_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_test_auth_db();

        // Créer deuxième école
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-2', 'École 2')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-target-4', 'target4@school.com', 'ACTIVE')",
            [],
        ).unwrap();

        // Direction sur school-1
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-caller-dir-1', 'dir1@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-dir-1', 'u-caller-dir-1', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-caller-dir-1", "school-1").unwrap();

        // Direction school-1 tente d'agir sur school-2
        let res = set_local_user_role_conn(&conn, "u-target-4", "school-2", "SECRETAIRE");
        assert!(
            res.is_err(),
            "La direction de school-1 ne doit pas pouvoir attribuer de rôle sur school-2"
        );
    }

    #[test]
    fn test_set_local_user_role_unknown_role_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-target-5', 'target5@school.com', 'ACTIVE')",
            [],
        ).unwrap();

        // Créer session SUPER_ADMIN
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-caller-sa-5', 'sa5@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let sa_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'SUPER_ADMIN'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-sa-5', 'u-caller-sa-5', 'school-1', ?1)",
            rusqlite::params![sa_role_id],
        ).unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-caller-sa-5", "school-1").unwrap();

        // Tentative d'attribuer un rôle inexistant dans le référentiel
        let res =
            set_local_user_role_conn(&conn, "u-target-5", "school-1", "ROLE_INVENTE_MALVEILLANT");
        assert!(
            res.is_err(),
            "L'attribution d'un rôle inconnu doit être rejetée"
        );
        assert!(res.unwrap_err().contains("Rôle invalide ou inexistant"));

        // Vérifier que la table `roles` n'a pas été polluée par une création dynamique
        let role_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM roles WHERE name = 'ROLE_INVENTE_MALVEILLANT'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            role_count, 0,
            "Aucun rôle inconnu ne doit être inséré dynamiquement dans roles"
        );
    }

    #[test]
    fn test_set_local_user_role_direction_and_super_admin_authorized_assignments() {
        let _guard = crate::auth_guard::lock_test_session();
        let conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-target-ok', 'ok@school.com', 'ACTIVE')",
            [],
        ).unwrap();

        // 1. Direction school-1 attribue SECRETAIRE sur school-1
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-dir-ok', 'dir-ok@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-dir-ok', 'u-dir-ok', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-dir-ok", "school-1").unwrap();

        let res_dir_sec = set_local_user_role_conn(&conn, "u-target-ok", "school-1", "SECRETAIRE");
        assert!(
            res_dir_sec.is_ok(),
            "La direction doit pouvoir attribuer SECRETAIRE sur son école : {:?}",
            res_dir_sec
        );

        let has_sec: i64 = conn.query_row(
            "SELECT COUNT(*) FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             WHERE ur.user_id = 'u-target-ok' AND ur.school_id = 'school-1' AND r.name = 'SECRETAIRE'",
            [],
            |r| r.get(0),
        ).unwrap();
        assert_eq!(has_sec, 1);

        // 2. Super Admin attribue SUPER_ADMIN à un utilisateur
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-sa-ok', 'sa-ok@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let sa_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'SUPER_ADMIN'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-sa-ok', 'u-sa-ok', 'school-1', ?1)",
            rusqlite::params![sa_role_id],
        ).unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-sa-ok", "school-1").unwrap();

        let res_sa = set_local_user_role_conn(&conn, "u-target-ok", "school-1", "SUPER_ADMIN");
        assert!(
            res_sa.is_ok(),
            "Le Super Admin doit pouvoir attribuer SUPER_ADMIN : {:?}",
            res_sa
        );
    }

    #[test]
    fn test_bootstrap_initial_super_admin_isolated_and_strict() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-first-admin', 'firstadmin@orion.app', 'ACTIVE')",
            [],
        ).unwrap();

        // 1. set_local_user_role_conn sans session doit ÉCHOUER même s'il n'y a aucun Super Admin en base
        let res_public =
            set_local_user_role_conn(&conn, "u-first-admin", "school-1", "SUPER_ADMIN");
        assert!(
            res_public.is_err(),
            "set_local_user_role public sans session doit être rejeté même si aucun SA n'existe"
        );

        // 2. L'amorçage contrôlé séparé doit RÉUSSIR quand aucun SA n'existe
        let res_bootstrap =
            bootstrap_initial_super_admin_conn(&mut conn, "u-first-admin", "school-1");
        assert!(
            res_bootstrap.is_ok(),
            "L'amorçage initial doit réussir pour le premier Super Admin : {:?}",
            res_bootstrap
        );

        // 3. Un second appel à bootstrap_initial_super_admin_conn doit être REJETÉ
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-second-admin', 'second@orion.app', 'ACTIVE')",
            [],
        ).unwrap();
        let res_bootstrap2 =
            bootstrap_initial_super_admin_conn(&mut conn, "u-second-admin", "school-1");
        assert!(
            res_bootstrap2.is_err(),
            "Un deuxième appel d'amorçage doit être rejeté"
        );
        assert!(res_bootstrap2
            .unwrap_err()
            .contains("un Super Administrateur existe déjà"));
    }

    #[test]
    fn test_bootstrap_super_admin_with_verified_cloud_user_succeeds_without_secret() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        // Garantir formellement qu'aucun secret maître SUPABASE_JWT_SECRET n'est présent
        std::env::remove_var("SUPABASE_JWT_SECRET");

        let verified_user = crate::auth_guard::CloudAuthUser {
            id: "u-legit-sa".to_string(),
            email: Some("superadmin@orion.app".to_string()),
        };

        let res = bootstrap_super_admin_with_verified_user(
            &mut conn,
            &verified_user,
            Some("u-legit-sa"),
            "school-main",
            Some("test-sync-token"),
        );
        assert!(
            res.is_ok(),
            "L'amorçage avec identité cloud vérifiée doit réussir sans secret maître : {:?}",
            res
        );

        // Vérifier l'insertion effective du rôle en base
        let sa_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             WHERE ur.user_id = 'u-legit-sa' AND r.name = 'SUPER_ADMIN'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            sa_count, 1,
            "Le premier Super Admin doit avoir son rôle persisté"
        );

        // Vérifier que la session locale a été établie
        let current_session =
            crate::auth_guard::get_authenticated_user(&conn).expect("Session active attendue");
        assert_eq!(current_session.user_id, "u-legit-sa");
        assert!(
            current_session.is_super_admin,
            "La session doit être reconnue comme Super Admin"
        );
    }

    #[test]
    fn test_bootstrap_super_admin_rejected_if_target_id_mismatch() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        std::env::remove_var("SUPABASE_JWT_SECRET");

        // L'utilisateur authentifié par le cloud est u-legit-sa, mais la requête prétend cibler u-other-victim
        let verified_user = crate::auth_guard::CloudAuthUser {
            id: "u-legit-sa".to_string(),
            email: Some("legit@orion.app".to_string()),
        };
        let res = bootstrap_super_admin_with_verified_user(
            &mut conn,
            &verified_user,
            Some("u-other-victim"),
            "school-main",
            None,
        );

        assert!(
            res.is_err(),
            "Toute tentative d'usurpation avec un target_user_id divergent doit être rejetée"
        );
        assert!(res.unwrap_err().contains("Usurpation d'identité détectée"));
    }

    #[test]
    fn test_bootstrap_super_admin_second_attempt_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        std::env::remove_var("SUPABASE_JWT_SECRET");

        // Première tentative : réussit
        let user1 = crate::auth_guard::CloudAuthUser {
            id: "u-sa-premier".to_string(),
            email: Some("premier@orion.app".to_string()),
        };
        let res1 =
            bootstrap_super_admin_with_verified_user(&mut conn, &user1, None, "school-main", None);
        assert!(res1.is_ok(), "Le premier amorçage doit réussir");

        // Deuxième tentative : même avec un utilisateur légitime, doit être irrévocablement rejetée
        let user2 = crate::auth_guard::CloudAuthUser {
            id: "u-sa-second".to_string(),
            email: Some("second@orion.app".to_string()),
        };
        let res2 =
            bootstrap_super_admin_with_verified_user(&mut conn, &user2, None, "school-main", None);
        assert!(res2.is_err(), "La deuxième tentative doit être rejetée");
        assert!(res2
            .unwrap_err()
            .contains("un Super Administrateur existe déjà"));
    }

    #[test]
    fn test_bootstrap_super_admin_concurrency_race() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();

        // Utiliser une base SQLite basée sur un fichier temporaire pour partager l'état entre deux connexions/threads
        let temp_dir = std::env::temp_dir();
        let db_path = temp_dir.join(format!("orion_race_test_{}.sqlite", uuid::Uuid::new_v4()));

        {
            let init_conn = rusqlite::Connection::open(&db_path).unwrap();
            init_conn.execute_batch(
                "CREATE TABLE roles (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL UNIQUE
                );
                CREATE TABLE users (
                    id TEXT PRIMARY KEY,
                    email TEXT,
                    username TEXT,
                    status TEXT NOT NULL DEFAULT 'ACTIVE'
                );
                CREATE TABLE schools (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL
                );
                CREATE TABLE user_roles (
                    id TEXT PRIMARY KEY,
                    user_id TEXT NOT NULL,
                    school_id TEXT,
                    role_id TEXT NOT NULL,
                    FOREIGN KEY(user_id) REFERENCES users(id),
                    FOREIGN KEY(school_id) REFERENCES schools(id),
                    FOREIGN KEY(role_id) REFERENCES roles(id)
                );
                INSERT INTO roles (id, name) VALUES ('r-sa', 'SUPER_ADMIN');
                INSERT INTO users (id, email, status) VALUES ('u-thread-1', 't1@orion.app', 'ACTIVE');
                INSERT INTO users (id, email, status) VALUES ('u-thread-2', 't2@orion.app', 'ACTIVE');"
            ).unwrap();
        }

        let p1 = db_path.clone();
        let handle1 = std::thread::spawn(move || {
            let mut conn = rusqlite::Connection::open(&p1).unwrap();
            conn.busy_timeout(std::time::Duration::from_millis(500))
                .unwrap();
            bootstrap_initial_super_admin_conn(&mut conn, "u-thread-1", "school-1")
        });

        let p2 = db_path.clone();
        let handle2 = std::thread::spawn(move || {
            let mut conn = rusqlite::Connection::open(&p2).unwrap();
            conn.busy_timeout(std::time::Duration::from_millis(500))
                .unwrap();
            bootstrap_initial_super_admin_conn(&mut conn, "u-thread-2", "school-1")
        });

        let r1 = handle1.join().unwrap();
        let r2 = handle2.join().unwrap();

        let verify_conn = rusqlite::Connection::open(&db_path).unwrap();
        let sa_count: i64 = verify_conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             WHERE r.name = 'SUPER_ADMIN'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // Exactement UN SEUL Super Admin doit avoir pu être créé, jamais deux
        assert_eq!(
            sa_count, 1,
            "En concurrence stricte, un et un seul Super Administrateur doit être créé"
        );

        let successes = [r1.is_ok(), r2.is_ok()]
            .into_iter()
            .filter(|&ok| ok)
            .count();
        assert_eq!(successes, 1, "Exactement un des deux threads doit réussir");

        // Nettoyer le fichier temporaire
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn test_bootstrap_super_admin_rollback_on_failure() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-rollback-candidate', 'rollback@orion.app', 'ACTIVE')",
            [],
        ).unwrap();

        // Forcer un échec lors de l'insertion finale dans user_roles via un trigger d'avortement
        conn.execute(
            "CREATE TRIGGER force_ur_failure BEFORE INSERT ON user_roles
             BEGIN
                 SELECT RAISE(ABORT, 'Erreur forcée pour tester le rollback atomique');
             END;",
            [],
        )
        .unwrap();

        // Tentative d'amorçage avec une nouvelle école qui serait insérée juste avant l'échec de user_roles
        let res = bootstrap_initial_super_admin_conn(
            &mut conn,
            "u-rollback-candidate",
            "school-must-rollback",
        );
        assert!(
            res.is_err(),
            "L'amorçage doit échouer lors de l'interruption de la transaction"
        );

        // Vérifier que la base est restée absolument propre :
        // 1. Aucun rôle SUPER_ADMIN créé
        let sa_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             WHERE r.name = 'SUPER_ADMIN'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            sa_count, 0,
            "En cas d'échec, aucun Super Admin ne doit subsister"
        );

        // 2. L'école insérée à l'étape précédente dans la même transaction a été rollbackée
        let school_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schools WHERE id = 'school-must-rollback'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            school_count, 0,
            "L'école insérée dans la transaction a été annulée par le rollback"
        );
    }

    #[test]
    fn test_set_local_user_role_non_regression_and_integration() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        // Aucun secret JWT maître nécessaire
        std::env::remove_var("SUPABASE_JWT_SECRET");

        // 1. Sans session, set_local_user_role_conn est rejeté
        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-target-integ', 'target@orion.app', 'ACTIVE')",
            [],
        ).unwrap();
        let res_no_session =
            set_local_user_role_conn(&conn, "u-target-integ", "school-1", "DIRECTION");
        assert!(res_no_session.is_err(), "Appel anonyme doit être rejeté");

        // 2. Amorçage légitime du premier Super Admin via identité cloud vérifiée
        let verified_sa = crate::auth_guard::CloudAuthUser {
            id: "u-founder-sa".to_string(),
            email: Some("founder@orion.app".to_string()),
        };
        let res_boot = bootstrap_super_admin_with_verified_user(
            &mut conn,
            &verified_sa,
            None,
            "school-1",
            None,
        );
        assert!(res_boot.is_ok(), "Amorçage légitime doit réussir");

        // 3. Le Super Admin maintenant authentifié peut utiliser set_local_user_role_conn
        let res_assign_dir =
            set_local_user_role_conn(&conn, "u-target-integ", "school-1", "DIRECTION");
        assert!(
            res_assign_dir.is_ok(),
            "Le Super Admin dûment amorcé doit pouvoir attribuer des rôles : {:?}",
            res_assign_dir
        );

        let has_dir: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles ur
             JOIN roles r ON r.id = ur.role_id
             WHERE ur.user_id = 'u-target-integ' AND r.name = 'DIRECTION'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            has_dir, 1,
            "Le rôle DIRECTION doit être attribué avec succès"
        );

        // 4. L'utilisateur DIRECTION nouvellement promu ne peut PAS s'auto-promouvoir en SUPER_ADMIN
        crate::auth_guard::establish_local_session(&conn, "u-target-integ", "school-1").unwrap();
        let res_illegal_elevation =
            set_local_user_role_conn(&conn, "u-target-integ", "school-1", "SUPER_ADMIN");
        assert!(
            res_illegal_elevation.is_err(),
            "Une DIRECTION ne peut pas s'auto-promouvoir en SUPER_ADMIN"
        );
    }

    #[test]
    fn test_establish_online_session_direction_success() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        std::env::remove_var("SUPABASE_JWT_SECRET");

        let auth_user = crate::auth_guard::CloudAuthUser {
            id: "u-cloud-dir-1".to_string(),
            email: Some("dir@school1.edu".to_string()),
        };
        let cloud_roles = vec![crate::auth_guard::CloudUserRole {
            school_id: Some("school-1".to_string()),
            role_name: "DIRECTION".to_string(),
        }];

        let res = establish_online_session_conn(
            &mut conn,
            &auth_user,
            &cloud_roles,
            Some("school-1"),
            "mock-valid-bearer-token",
        );
        assert!(
            res.is_ok(),
            "L'établissement de session en ligne doit réussir : {:?}",
            res
        );
        let profile = res.unwrap();
        assert_eq!(profile.user_id, "u-cloud-dir-1");
        assert_eq!(profile.school_id, "school-1");

        // Vérifier que CURRENT_SESSION est active et valide
        let sess =
            crate::auth_guard::get_authenticated_user(&conn).expect("Session doit être reconnue");
        assert_eq!(sess.user_id, "u-cloud-dir-1");
        assert_eq!(sess.school_id, "school-1");
        assert!(sess.roles.contains(&"DIRECTION".to_string()));
        assert!(!sess.is_super_admin);

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_establish_online_session_super_admin_can_access_any_school() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        std::env::remove_var("SUPABASE_JWT_SECRET");

        let auth_user = crate::auth_guard::CloudAuthUser {
            id: "u-cloud-sa".to_string(),
            email: Some("sa@orion.app".to_string()),
        };
        let cloud_roles = vec![crate::auth_guard::CloudUserRole {
            school_id: None,
            role_name: "SUPER_ADMIN".to_string(),
        }];

        let res = establish_online_session_conn(
            &mut conn,
            &auth_user,
            &cloud_roles,
            Some("school-custom-target"),
            "token-sa",
        );
        assert!(res.is_ok());
        let profile = res.unwrap();
        assert_eq!(profile.school_id, "school-custom-target");
        assert_eq!(profile.role_name.as_deref(), Some("SUPER_ADMIN"));

        let sess = crate::auth_guard::get_authenticated_user(&conn).unwrap();
        assert!(sess.is_super_admin);
        assert_eq!(sess.school_id, "school-custom-target");

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_establish_online_session_global_super_admin_detached_from_school() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        std::env::remove_var("SUPABASE_JWT_SECRET");

        let auth_user = crate::auth_guard::CloudAuthUser {
            id: "u-cloud-sa-global".to_string(),
            email: Some("global-sa@orion.app".to_string()),
        };
        let cloud_roles = vec![crate::auth_guard::CloudUserRole {
            school_id: None,
            role_name: "SUPER_ADMIN".to_string(),
        }];

        let profile = establish_online_session_conn(
            &mut conn,
            &auth_user,
            &cloud_roles,
            None,
            "token-sa-global",
        )
        .expect("La session SUPER_ADMIN globale sans école doit réussir");

        assert_eq!(profile.school_id, "");
        assert_eq!(profile.role_name.as_deref(), Some("SUPER_ADMIN"));

        let fake_school_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM schools WHERE id = 'school-main' OR id = ''",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            fake_school_count, 0,
            "Aucune école fictive school-main ne doit être créée"
        );

        let stored_role_school: Option<String> = conn
            .query_row(
                "SELECT ur.school_id FROM user_roles ur
                 JOIN roles r ON r.id = ur.role_id
                 WHERE ur.user_id = 'u-cloud-sa-global' AND r.name = 'SUPER_ADMIN'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored_role_school, None);

        let sync_input = SyncLocalUserInput {
            token: Some("token-sa-global"),
            user_id: "u-cloud-sa-global",
            school_id: "",
            school_name: "Établissement",
            first_name: Some("Super"),
            last_name: Some("Admin"),
            staff_id: None,
            role_name: Some("SUPER_ADMIN"),
            short_name: None,
            address: None,
            city: None,
            country: None,
            phone_primary: None,
            phone_secondary: None,
            school_email: None,
            website: None,
            currency: None,
            timezone: None,
            logo_url: None,
        };
        sync_local_user_conn(&mut conn, &sync_input)
            .expect("La synchronisation locale d'un SUPER_ADMIN global doit réussir");

        let stored_profile_school: Option<String> = conn
            .query_row(
                "SELECT school_id FROM profiles WHERE user_id = 'u-cloud-sa-global'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored_profile_school, None);

        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-temp', 'École Temporaire')",
            [],
        )
        .unwrap();
        purge_school_data(&mut conn, "school-temp").unwrap();

        let preserved_roles: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles WHERE user_id = 'u-cloud-sa-global'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            preserved_roles, 1,
            "La purge d'une école ne doit jamais supprimer le SUPER_ADMIN global"
        );

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_establish_online_session_rejects_unauthorized_school() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        let auth_user = crate::auth_guard::CloudAuthUser {
            id: "u-attacker-dir".to_string(),
            email: Some("attacker@school1.edu".to_string()),
        };
        let cloud_roles = vec![crate::auth_guard::CloudUserRole {
            school_id: Some("school-1".to_string()),
            role_name: "DIRECTION".to_string(),
        }];

        // L'utilisateur est autorisé sur school-1, mais tente d'ouvrir school-forbidden
        let res = establish_online_session_conn(
            &mut conn,
            &auth_user,
            &cloud_roles,
            Some("school-forbidden"),
            "token",
        );
        assert!(
            res.is_err(),
            "L'accès à un établissement non autorisé doit être rejeté"
        );
        assert!(res.unwrap_err().contains("Accès refusé"));

        // Vérifier qu'aucune session n'a été créée
        assert!(crate::auth_guard::get_authenticated_user(&conn).is_err());
    }

    #[test]
    fn test_establish_online_session_rejects_user_without_any_school() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        let auth_user = crate::auth_guard::CloudAuthUser {
            id: "u-no-school".to_string(),
            email: Some("orphan@orion.app".to_string()),
        };
        // Aucun rôle cloud avec school_id
        let cloud_roles: Vec<crate::auth_guard::CloudUserRole> = vec![];

        let res = establish_online_session_conn(&mut conn, &auth_user, &cloud_roles, None, "token");
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("Aucun établissement autorisé"));
        assert!(crate::auth_guard::get_authenticated_user(&conn).is_err());
    }

    #[test]
    fn test_establish_online_session_rejects_suspended_local_account() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-suspended-user', 'susp@orion.app', 'SUSPENDED')",
            [],
        ).unwrap();

        let auth_user = crate::auth_guard::CloudAuthUser {
            id: "u-suspended-user".to_string(),
            email: Some("susp@orion.app".to_string()),
        };
        let cloud_roles = vec![crate::auth_guard::CloudUserRole {
            school_id: Some("school-1".to_string()),
            role_name: "DIRECTION".to_string(),
        }];

        let res = establish_online_session_conn(
            &mut conn,
            &auth_user,
            &cloud_roles,
            Some("school-1"),
            "token",
        );
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("suspendu ou inactif"));
        assert!(crate::auth_guard::get_authenticated_user(&conn).is_err());
    }

    #[test]
    fn test_establish_online_session_replaces_active_session_and_cleans_on_failure() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        // 1. Établir une première session valide pour u-legit
        let auth_legit = crate::auth_guard::CloudAuthUser {
            id: "u-legit".to_string(),
            email: Some("legit@orion.app".to_string()),
        };
        let roles_legit = vec![crate::auth_guard::CloudUserRole {
            school_id: Some("school-1".to_string()),
            role_name: "DIRECTION".to_string(),
        }];
        assert!(establish_online_session_conn(
            &mut conn,
            &auth_legit,
            &roles_legit,
            Some("school-1"),
            "token-1"
        )
        .is_ok());
        assert_eq!(
            crate::auth_guard::get_authenticated_user(&conn)
                .unwrap()
                .user_id,
            "u-legit"
        );

        // 2. Une tentative frauduleuse ou invalide survient
        let auth_bad = crate::auth_guard::CloudAuthUser {
            id: "u-bad".to_string(),
            email: Some("bad@orion.app".to_string()),
        };
        let res_bad = establish_online_session_conn(&mut conn, &auth_bad, &[], None, "bad-token");
        assert!(res_bad.is_err());

        // 3. Vérifier que l'ancienne session u-legit n'a PAS subsisté
        let sess_after = crate::auth_guard::get_authenticated_user(&conn);
        assert!(
            sess_after.is_err(),
            "En cas d'échec, aucune session résiduelle ne doit être conservée"
        );
    }

    /// SEC-VERIFY3-06a : un SUPER_ADMIN exclusivement local (sans cloud) ne peut pas s'élever.
    /// cloud_roles est vide → is_super_admin = false → aucun établissement autorisé → rejet.
    #[test]
    fn test_establish_online_session_local_super_admin_cannot_bypass_cloud() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        // Insérer un utilisateur avec SUPER_ADMIN uniquement dans SQLite local
        conn.execute(
            "INSERT INTO users (id, email, username, status) VALUES ('u-local-sa', 'localsa@orion.app', 'localsa', 'ACTIVE')",
            [],
        ).unwrap();
        let sa_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'SUPER_ADMIN'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-local-sa', 'u-local-sa', 'school-1', ?1)",
            rusqlite::params![sa_role_id],
        ).unwrap();

        // cloud_roles vide = Supabase ne connaît pas ce rôle
        let auth = crate::auth_guard::CloudAuthUser {
            id: "u-local-sa".to_string(),
            email: Some("localsa@orion.app".to_string()),
        };
        let result = establish_online_session_conn(&mut conn, &auth, &[], None, "token-local-sa");

        assert!(
            result.is_err(),
            "Un SUPER_ADMIN présent uniquement dans SQLite ne doit pas pouvoir s'élever via establish_online_session"
        );
        // Aucune session résiduelle
        assert!(crate::auth_guard::get_authenticated_user(&conn).is_err());
    }

    /// SEC-VERIFY3-06b : une école révoquée dans Supabase mais présente dans SQLite n'est pas réintroduite.
    /// L'accès à cette école doit être refusé même si elle figure en base locale.
    #[test]
    fn test_establish_online_session_local_school_not_in_cloud_is_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        // Établissement révoqué présent uniquement en SQLite
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-revoked', 'École révoquée')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO users (id, email, username, status) VALUES ('u-revoked', 'revoked@orion.app', 'revoked', 'ACTIVE')",
            [],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-revoked', 'u-revoked', 'school-revoked', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();

        // cloud_roles ne contient que school-1 (school-revoked a été révoquée)
        let auth = crate::auth_guard::CloudAuthUser {
            id: "u-revoked".to_string(),
            email: Some("revoked@orion.app".to_string()),
        };
        let cloud_roles = vec![crate::auth_guard::CloudUserRole {
            school_id: Some("school-1".to_string()),
            role_name: "DIRECTION".to_string(),
        }];

        // Demande explicite d'accès à l'école révoquée → doit être rejetée
        let result = establish_online_session_conn(
            &mut conn,
            &auth,
            &cloud_roles,
            Some("school-revoked"),
            "token-revoked",
        );
        assert!(
            result.is_err(),
            "L'accès à une école révoquée dans Supabase doit être refusé même si elle est dans SQLite"
        );
        // Aucune session résiduelle
        assert!(crate::auth_guard::get_authenticated_user(&conn).is_err());
    }

    #[test]
    fn test_establish_online_session_handles_email_and_username_collision() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        // Ajouter l'index unique exact de migration 23 si absent du setup minimal
        let _ = conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_users_username ON users(username COLLATE NOCASE)",
            [],
        );
        conn.execute(
            "INSERT INTO users (id, email, username, status) VALUES ('legacy-dir-uuid', 'dir@csl.tg', 'dir@csl.tg', 'ACTIVE')",
            [],
        )
        .unwrap();

        let auth = crate::auth_guard::CloudAuthUser {
            id: "supabase-dir-uuid-2".to_string(),
            email: Some("dir@csl.tg".to_string()),
        };
        let cloud_roles = vec![crate::auth_guard::CloudUserRole {
            school_id: Some("school-1".to_string()),
            role_name: "DIRECTION".to_string(),
        }];

        let result = establish_online_session_conn(
            &mut conn,
            &auth,
            &cloud_roles,
            Some("school-1"),
            "token-dir",
        );
        assert!(result.is_ok(), "Une collision email/username locale active doit être réassociée proprement: {:?}", result);
        let sess = crate::auth_guard::get_authenticated_user(&conn).unwrap();
        assert_eq!(sess.user_id, "supabase-dir-uuid-2");
        assert!(sess.roles.iter().any(|r| r == "DIRECTION"));
    }

    /// Vérifie l'isolation multi-tenant pour les élèves et le personnel par identifiant :
    /// Un utilisateur de school-1 ne peut pas accéder aux élèves ou photos du personnel de school-2.
    #[test]
    fn test_cross_school_student_and_staff_access_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        // Créer une 2ème école et des entités rattachées
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-2', 'École B')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, school_id, first_name, last_name) VALUES ('st-2', 'school-2', 'Alice', 'Dupont')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO staff (id, school_id, nom, prenoms, created_at, updated_at) VALUES ('stf-2', 'school-2', 'Martin', 'Bob', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [],
        ).unwrap();

        // Utilisateur Direction dans school-1
        conn.execute(
            "INSERT INTO users (id, email, username, status) VALUES ('u-dir-s1', 'dir@school1.com', 'dir1', 'ACTIVE')",
            [],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-dir-s1', 'u-dir-s1', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-dir-s1", "school-1").unwrap();

        // 1. Accès à l'élève de school-2 depuis une session school-1 : doit échouer
        let student_school: Result<String, _> = conn.query_row(
            "SELECT school_id FROM students WHERE id = ?1",
            rusqlite::params!["st-2"],
            |r| r.get(0),
        );
        assert!(student_school.is_ok());
        let res_student = crate::auth_guard::authorize(
            &conn,
            &student_school.unwrap(),
            &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
        );
        assert!(
            res_student.is_err(),
            "L'accès à un élève d'un autre établissement doit être bloqué"
        );

        // 2. Accès au personnel de school-2 depuis school-1 : doit échouer
        let staff_school: Result<String, _> = conn.query_row(
            "SELECT school_id FROM staff WHERE id = ?1",
            rusqlite::params!["stf-2"],
            |r| r.get(0),
        );
        assert!(staff_school.is_ok());
        let res_staff = crate::auth_guard::authorize(
            &conn,
            &staff_school.unwrap(),
            &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
        );
        assert!(
            res_staff.is_err(),
            "L'accès au personnel d'un autre établissement doit être bloqué"
        );
    }

    /// Vérifie la séparation des rôles (RBAC) pour les commandes sensibles :
    /// - delete_academic_year réservé à DIRECTION
    /// - get_financial_dashboard réservé à DIRECTION et COMPTABLE
    #[test]
    fn test_role_rbac_financial_and_academic_year_checks() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        // Créer un utilisateur PROFESSEUR
        conn.execute(
            "INSERT INTO users (id, email, username, status) VALUES ('u-prof', 'prof@school1.com', 'prof1', 'ACTIVE')",
            [],
        ).unwrap();
        let prof_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'PROFESSEUR'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-prof', 'u-prof', 'school-1', ?1)",
            rusqlite::params![prof_role_id],
        ).unwrap();

        // Session PROFESSEUR
        crate::auth_guard::establish_local_session(&conn, "u-prof", "school-1").unwrap();

        // 1. Suppression année scolaire par un prof : rejeté
        let res_delete_year = crate::auth_guard::authorize(&conn, "school-1", &["DIRECTION"]);
        assert!(
            res_delete_year.is_err(),
            "Un professeur ne doit pas pouvoir supprimer une année scolaire"
        );

        // 2. Dashboard financier par un prof : rejeté
        let res_finance =
            crate::auth_guard::authorize(&conn, "school-1", &["DIRECTION", "COMPTABLE"]);
        assert!(
            res_finance.is_err(),
            "Un professeur ne doit pas pouvoir accéder au tableau de bord financier"
        );

        // 3. Consultation des élèves par un prof : autorisé
        let res_students = crate::auth_guard::authorize(
            &conn,
            "school-1",
            &["DIRECTION", "SECRETAIRE", "COMPTABLE", "PROFESSEUR"],
        );
        assert!(
            res_students.is_ok(),
            "Un professeur doit pouvoir consulter les élèves"
        );
    }

    #[test]
    fn test_get_current_user_roles_without_session_is_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-roles-self', 'self@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-roles-self', 'u-roles-self', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();

        let res = get_current_user_roles_conn(&conn, "u-roles-self", "school-1");
        assert!(
            res.is_err(),
            "Sans session valide, aucun rôle ne doit être retourné"
        );
        assert!(res.unwrap_err().contains("session non authentifiée"));

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_get_current_user_roles_other_user_is_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES
             ('u-roles-caller', 'caller@school.com', 'ACTIVE'),
             ('u-roles-victim', 'victim@school.com', 'ACTIVE')",
            [],
        )
        .unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES
             ('ur-roles-caller', 'u-roles-caller', 'school-1', ?1),
             ('ur-roles-victim', 'u-roles-victim', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        )
        .unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-roles-caller", "school-1").unwrap();

        let res = get_current_user_roles_conn(&conn, "u-roles-victim", "school-1");
        assert!(
            res.is_err(),
            "Un utilisateur ne doit pas pouvoir lire les rôles d'un autre compte"
        );
        assert!(res.unwrap_err().contains("vos propres rôles"));

        let own = get_current_user_roles_conn(&conn, "u-roles-caller", "school-1");
        assert!(
            own.is_ok(),
            "La consultation de ses propres rôles doit rester possible : {:?}",
            own
        );
        assert!(own.unwrap().contains(&"DIRECTION".to_string()));

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_get_current_user_roles_self_and_own_school_allowed() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-2', 'École 2')",
            [],
        )
        .unwrap();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-roles-own', 'own@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-roles-own', 'u-roles-own', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-roles-own", "school-1").unwrap();

        let own_school = get_current_user_roles_conn(&conn, "u-roles-own", "school-1");
        assert!(
            own_school.is_ok(),
            "La consultation locale authentifiée doit conserver son comportement normal : {:?}",
            own_school
        );
        assert!(own_school.unwrap().contains(&"DIRECTION".to_string()));

        let other_school = get_current_user_roles_conn(&conn, "u-roles-own", "school-2");
        assert!(
            other_school.is_err(),
            "Un utilisateur non SUPER_ADMIN ne doit pas consulter un autre établissement"
        );
        assert!(other_school.unwrap_err().contains("établissement"));

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_get_current_user_roles_super_admin_exception_is_limited() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-2', 'École 2')",
            [],
        )
        .unwrap();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES
             ('u-roles-sa', 'sa@school.com', 'ACTIVE'),
             ('u-roles-other-sa', 'other@school.com', 'ACTIVE')",
            [],
        )
        .unwrap();
        let sa_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'SUPER_ADMIN'", [], |r| {
                r.get(0)
            })
            .unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES
             ('ur-roles-sa', 'u-roles-sa', 'school-1', ?1),
             ('ur-roles-other-sa', 'u-roles-other-sa', 'school-2', ?2)",
            rusqlite::params![sa_role_id, dir_role_id],
        )
        .unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-roles-sa", "school-1").unwrap();
        let session = crate::auth_guard::get_authenticated_user(&conn).unwrap();
        assert!(
            session.is_super_admin,
            "Le privilège SUPER_ADMIN doit provenir de la session authentifiée"
        );

        let cross_school = get_current_user_roles_conn(&conn, "u-roles-sa", "school-2");
        assert!(
            cross_school.is_ok(),
            "Le SUPER_ADMIN peut consulter ses propres rôles dans un autre établissement : {:?}",
            cross_school
        );
        assert!(cross_school.unwrap().contains(&"SUPER_ADMIN".to_string()));

        let other_user = get_current_user_roles_conn(&conn, "u-roles-other-sa", "school-2");
        assert!(other_user.is_err(), "L'exception SUPER_ADMIN ne doit jamais autoriser la lecture des rôles d'un autre utilisateur");
        assert!(other_user.unwrap_err().contains("vos propres rôles"));

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_register_device_requires_session_and_rejects_foreign_school() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-device-dir', 'device-dir@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-device-dir', 'u-device-dir', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();

        let no_session = register_device_conn(
            &mut conn,
            Some("school-1".to_string()),
            "device-1",
            "PC",
            "Windows",
        );
        assert!(
            no_session.is_err(),
            "Sans session, aucun appareil ne doit être enregistré"
        );

        crate::auth_guard::establish_local_session(&conn, "u-device-dir", "school-1").unwrap();
        let foreign = register_device_conn(
            &mut conn,
            Some("school-2".to_string()),
            "device-1",
            "PC",
            "Windows",
        );
        assert!(
            foreign.is_err(),
            "Le school_id du frontend ne doit pas pouvoir changer l'établissement"
        );

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_register_device_enforces_local_max_devices_and_reuses_identity() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = setup_test_auth_db();

        conn.execute(
            "INSERT INTO users (id, email, status) VALUES ('u-device-quota', 'quota@school.com', 'ACTIVE')",
            [],
        ).unwrap();
        let dir_role_id: String = conn
            .query_row("SELECT id FROM roles WHERE name = 'DIRECTION'", [], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES ('ur-device-quota', 'u-device-quota', 'school-1', ?1)",
            rusqlite::params![dir_role_id],
        ).unwrap();
        conn.execute(
            "UPDATE licenses SET is_current = 0, status = 'SUPERSEDED' WHERE school_id = 'school-1' AND is_current = 1",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO licenses (id, school_id, license_key, status, max_devices, is_current)
             VALUES ('lic-device-1', 'school-1', 'ORION-DEV1-QUOTA-001', 'ACTIVE', 1, 1)",
            [],
        )
        .unwrap();

        crate::auth_guard::establish_local_session(&conn, "u-device-quota", "school-1").unwrap();

        let first = register_device_conn(
            &mut conn,
            Some("school-1".to_string()),
            "device-1",
            "PC 1",
            "Windows",
        );
        assert!(
            first.is_ok(),
            "Le premier appareil doit être accepté : {:?}",
            first
        );

        let second = register_device_conn(
            &mut conn,
            Some("school-1".to_string()),
            "device-2",
            "PC 2",
            "Windows",
        );
        assert!(
            second.is_err(),
            "Le deuxième appareil doit être refusé avec max_devices=1"
        );
        assert!(second.unwrap_err().contains("Limite d'appareils"));

        let reused = register_device_conn(
            &mut conn,
            Some("school-1".to_string()),
            "device-1",
            "PC 1",
            "Windows",
        );
        assert!(
            reused.is_ok(),
            "La réutilisation du même appareil doit rester possible"
        );
        let active: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM devices WHERE school_id = 'school-1' AND status = 'ACTIVE'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(active, 1, "Aucun doublon ne doit être créé");

        conn.execute(
            "UPDATE devices SET status = 'REVOKED', deleted_at = 1 WHERE device_identifier = 'device-1'",
            [],
        ).unwrap();
        let after_release = register_device_conn(
            &mut conn,
            Some("school-1".to_string()),
            "device-2",
            "PC 2",
            "Windows",
        );
        assert!(
            after_release.is_ok(),
            "Un nouvel appareil doit pouvoir prendre la place libérée : {:?}",
            after_release
        );

        crate::auth_guard::clear_session();
    }

    fn make_signed_lic_rec_and_token(
        id: &str,
        school_id: &str,
        license_key: &str,
        max_devices: i64,
        device_identifier: &str,
    ) -> (LicenseRec, String) {
        let now = chrono::Utc::now();
        let starts = (now - chrono::Duration::days(1)).to_rfc3339();
        let expires = (now + chrono::Duration::days(30)).to_rfc3339();
        let iat = now.timestamp();
        let exp = iat + 7 * 24 * 60 * 60;
        let claims = LicenseClaims {
            iss: "orion-license".to_string(),
            sub: id.to_string(),
            license_id: id.to_string(),
            school_id: school_id.to_string(),
            license_key: license_key.to_string(),
            status: "ACTIVE".to_string(),
            starts_at: Some(starts.clone()),
            expires_at: Some(expires.clone()),
            is_current: true,
            max_devices,
            device_id: "11111111-1111-4111-8111-111111111111".to_string(),
            device_identifier: device_identifier.to_string(),
            jti: Some(format!("jti-{}", id)),
            iat,
            exp,
        };
        let header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
        let key = jsonwebtoken::EncodingKey::from_rsa_pem(crate::test_keys::TEST_RSA_PRIVATE_KEY_A.as_bytes()).unwrap();
        let token = jsonwebtoken::encode(&header, &claims, &key).unwrap();
        let rec = LicenseRec {
            id: id.to_string(),
            school_id: school_id.to_string(),
            license_key: license_key.to_string(),
            status: "ACTIVE".to_string(),
            starts_at: Some(starts),
            expires_at: Some(expires),
            max_devices: Some(max_devices),
            is_current: true,
        };
        (rec, token)
    }

    #[test]
    fn test_lic03_first_activation_binds_device_to_current_license() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&conn).unwrap();
        crate::commands::set_test_license_public_key_pem(Some(crate::test_keys::TEST_RSA_PUBLIC_KEY_A));
        crate::commands::set_test_device_identifier(Some("device-virgin-1"));

        conn.execute("INSERT INTO schools (id, name) VALUES ('school-1', 'École Vierge')", []).unwrap();
        insert_check_role_user(&conn, "u-lic03-1", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-lic03-1", "school-1", "DIRECTION");
        crate::auth_guard::establish_local_session(&conn, "u-lic03-1", "school-1").unwrap();

        // Avant save_license : register_device doit refuser (jamais de license_id = NULL)
        let before_save = register_device_conn(&mut conn, Some("school-1".to_string()), "device-virgin-1", "PC-1", "Windows");
        assert!(before_save.is_err());

        // Persistance de la licence puis liaison de l'appareil
        let (lic, token) = make_signed_lic_rec_and_token("lic-virgin-1", "school-1", "ORION-VIRG-0001-0001", 3, "device-virgin-1");
        save_license_conn(&mut conn, &token, &lic).unwrap();
        register_device_conn(&mut conn, Some("school-1".to_string()), "device-virgin-1", "PC-1", "Windows").unwrap();

        let (bound_lic_id, status): (Option<String>, String) = conn
            .query_row(
                "SELECT license_id, status FROM devices WHERE device_identifier = 'device-virgin-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(bound_lic_id.as_deref(), Some("lic-virgin-1"));
        assert_eq!(status, "ACTIVE");
        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_lic03_reactivation_same_computer_no_duplicates() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&conn).unwrap();
        crate::commands::set_test_license_public_key_pem(Some(crate::test_keys::TEST_RSA_PUBLIC_KEY_A));
        crate::commands::set_test_device_identifier(Some("device-same-pc"));

        conn.execute("INSERT INTO schools (id, name) VALUES ('school-1', 'École Test')", []).unwrap();
        insert_check_role_user(&conn, "u-lic03-2", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-lic03-2", "school-1", "DIRECTION");
        crate::auth_guard::establish_local_session(&conn, "u-lic03-2", "school-1").unwrap();

        let (lic, token) = make_signed_lic_rec_and_token("lic-react-1", "school-1", "ORION-REAC-0001-0001", 1, "device-same-pc");
        save_license_conn(&mut conn, &token, &lic).unwrap();
        register_device_conn(&mut conn, Some("school-1".to_string()), "device-same-pc", "PC-A", "Windows").unwrap();

        // Réactivation sur le même ordinateur
        save_license_conn(&mut conn, &token, &lic).unwrap();
        register_device_conn(&mut conn, Some("school-1".to_string()), "device-same-pc", "PC-A-RENAMED", "Windows").unwrap();

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM devices WHERE device_identifier = 'device-same-pc'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "Aucun doublon ne doit être créé lors d'une réactivation");

        let bound_lic_id: Option<String> = conn
            .query_row("SELECT license_id FROM devices WHERE device_identifier = 'device-same-pc'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(bound_lic_id.as_deref(), Some("lic-react-1"));
        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_lic03_license_renewal_and_change_updates_device_license_id() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&conn).unwrap();
        crate::commands::set_test_license_public_key_pem(Some(crate::test_keys::TEST_RSA_PUBLIC_KEY_A));
        crate::commands::set_test_device_identifier(Some("device-renew-1"));

        conn.execute("INSERT INTO schools (id, name) VALUES ('school-1', 'École Test')", []).unwrap();
        insert_check_role_user(&conn, "u-lic03-3", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-lic03-3", "school-1", "DIRECTION");
        crate::auth_guard::establish_local_session(&conn, "u-lic03-3", "school-1").unwrap();

        // 1. Licence initiale
        let (lic1, tok1) = make_signed_lic_rec_and_token("lic-1", "school-1", "ORION-KEY1-0001-0001", 2, "device-renew-1");
        save_license_conn(&mut conn, &tok1, &lic1).unwrap();
        register_device_conn(&mut conn, Some("school-1".to_string()), "device-renew-1", "PC-1", "Windows").unwrap();

        // 2. Renouvellement / Changement vers lic-2
        let (lic2, tok2) = make_signed_lic_rec_and_token("lic-2", "school-1", "ORION-KEY2-0002-0002", 2, "device-renew-1");
        save_license_conn(&mut conn, &tok2, &lic2).unwrap();
        register_device_conn(&mut conn, Some("school-1".to_string()), "device-renew-1", "PC-1", "Windows").unwrap();

        let bound_lic_id: Option<String> = conn
            .query_row("SELECT license_id FROM devices WHERE device_identifier = 'device-renew-1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(bound_lic_id.as_deref(), Some("lic-2"));

        // Vérifier que l'historique des licences et appareils est conservé
        let lic1_status: String = conn.query_row("SELECT status FROM licenses WHERE id = 'lic-1'", [], |r| r.get(0)).unwrap();
        assert_eq!(lic1_status, "SUPERSEDED");
        let dev_count: i64 = conn.query_row("SELECT COUNT(*) FROM devices WHERE school_id = 'school-1'", [], |r| r.get(0)).unwrap();
        assert_eq!(dev_count, 1);
        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_lic03_active_devices_always_have_valid_license_id_and_respect_quota() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&conn).unwrap();
        crate::commands::set_test_license_public_key_pem(Some(crate::test_keys::TEST_RSA_PUBLIC_KEY_A));
        crate::commands::set_test_device_identifier(Some("device-q1"));

        conn.execute("INSERT INTO schools (id, name) VALUES ('school-1', 'École 1'), ('school-2', 'École 2')", []).unwrap();
        insert_check_role_user(&conn, "u-lic03-q1", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-lic03-q1", "school-1", "DIRECTION");
        insert_check_role_user(&conn, "u-lic03-q2", "school-2", "ACTIVE", false);
        grant_check_role(&conn, "u-lic03-q2", "school-2", "DIRECTION");

        crate::auth_guard::establish_local_session(&conn, "u-lic03-q1", "school-1").unwrap();
        let (lic1, tok1) = make_signed_lic_rec_and_token("lic-q1", "school-1", "ORION-QUOT-0001-0001", 1, "device-q1");
        save_license_conn(&mut conn, &tok1, &lic1).unwrap();
        register_device_conn(&mut conn, Some("school-1".to_string()), "device-q1", "PC-1", "Windows").unwrap();

        // Dépassement du quota d'appareils
        let over_quota = register_device_conn(&mut conn, Some("school-1".to_string()), "device-q2", "PC-2", "Windows");
        assert!(over_quota.is_err());

        // Un appareil déjà lié à school-1 ne peut pas être associé à school-2
        crate::auth_guard::clear_session();
        crate::commands::set_test_device_identifier(Some("device-q1"));
        crate::auth_guard::establish_local_session(&conn, "u-lic03-q2", "school-2").unwrap();
        let (lic2, tok2) = make_signed_lic_rec_and_token("lic-q2", "school-2", "ORION-QUOT-0002-0002", 2, "device-q1");
        save_license_conn(&mut conn, &tok2, &lic2).unwrap();
        let cross_school = register_device_conn(&mut conn, Some("school-2".to_string()), "device-q1", "PC-1", "Windows");
        assert!(cross_school.is_err());

        // Chaque appareil actif possède un license_id non-NULL et existant dans licenses
        let invalid_active: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM devices d
                 WHERE d.status = 'ACTIVE' AND (d.deleted_at IS NULL OR d.deleted_at = 0)
                   AND (d.license_id IS NULL OR NOT EXISTS (SELECT 1 FROM licenses l WHERE l.id = d.license_id))",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(invalid_active, 0);
        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_check_user_role_requires_authenticated_session() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        let result = check_user_role_conn(&conn, "u-caller", "school-1", "DIRECTION");
        assert!(
            result.is_err(),
            "Sans session, aucun rôle ne doit être révélé"
        );
        assert!(result.unwrap_err().contains("Non authentifié"));
    }

    #[test]
    fn test_check_user_role_rejects_another_user_even_if_super_admin() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        insert_check_role_user(&conn, "u-caller", "school-1", "ACTIVE", false);
        insert_check_role_user(&conn, "u-target-sa", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-target-sa", "school-1", "SUPER_ADMIN");
        crate::auth_guard::establish_local_session(&conn, "u-caller", "school-1").unwrap();

        let result = check_user_role_conn(&conn, "u-target-sa", "school-1", "SUPER_ADMIN");
        assert!(
            result.is_err(),
            "Le user_id du frontend ne doit jamais désigner un autre compte"
        );
        assert!(result.unwrap_err().contains("vos propres rôles"));

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_check_user_role_rejects_inactive_account() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        insert_check_role_user(&conn, "u-caller", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-caller", "school-1", "DIRECTION");
        crate::auth_guard::establish_local_session(&conn, "u-caller", "school-1").unwrap();
        conn.execute(
            "UPDATE users SET status = 'INACTIVE' WHERE id = 'u-caller'",
            [],
        )
        .unwrap();

        let result = check_user_role_conn(&conn, "u-caller", "school-1", "DIRECTION");
        assert!(
            result.is_err(),
            "Un compte inactif ne doit plus consulter ses rôles"
        );
        assert!(result.unwrap_err().contains("Non authentifié"));

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_check_user_role_rejects_soft_deleted_profile() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        insert_check_role_user(&conn, "u-caller", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-caller", "school-1", "DIRECTION");
        crate::auth_guard::establish_local_session(&conn, "u-caller", "school-1").unwrap();
        conn.execute(
            "UPDATE profiles SET deleted_at = '2026-01-01 00:00:00' WHERE user_id = 'u-caller'",
            [],
        )
        .unwrap();

        let result = check_user_role_conn(&conn, "u-caller", "school-1", "DIRECTION");
        assert!(
            result.is_err(),
            "Un profil supprimé logiquement ne doit plus consulter ses rôles"
        );
        assert!(result.unwrap_err().contains("Profil utilisateur supprimé"));

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_check_user_role_rejects_school_change_for_non_super_admin() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-2', 'École 2')",
            [],
        )
        .unwrap();

        insert_check_role_user(&conn, "u-caller", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-caller", "school-1", "DIRECTION");
        crate::auth_guard::establish_local_session(&conn, "u-caller", "school-1").unwrap();

        let result = check_user_role_conn(&conn, "u-caller", "school-2", "DIRECTION");
        assert!(
            result.is_err(),
            "Un DIRECTION ne doit pas vérifier de rôles dans un autre établissement"
        );
        assert!(result.unwrap_err().contains("pas autorité"));

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_check_user_role_allows_super_admin_cross_school() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('school-2', 'École 2')",
            [],
        )
        .unwrap();

        insert_check_role_user(&conn, "u-sa", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-sa", "school-1", "SUPER_ADMIN");
        crate::auth_guard::establish_local_session(&conn, "u-sa", "school-1").unwrap();

        let result = check_user_role_conn(&conn, "u-sa", "school-2", "DIRECTION");
        assert_eq!(
            result,
            Ok(true),
            "Le SUPER_ADMIN authentifié peut vérifier un rôle dans un autre établissement"
        );

        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_check_user_role_normal_access_and_specific_roles() {
        let _guard = crate::auth_guard::lock_test_session();
        crate::auth_guard::clear_session();
        let conn = setup_test_auth_db();

        insert_check_role_user(&conn, "u-caller", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-caller", "school-1", "DIRECTION");
        crate::auth_guard::establish_local_session(&conn, "u-caller", "school-1").unwrap();

        assert_eq!(
            check_user_role_conn(&conn, "u-caller", "school-1", "PROFESSEUR"),
            Ok(true),
            "La logique DIRECTION doit rester conservée"
        );
        assert_eq!(
            check_user_role_conn(&conn, "u-caller", "school-1", "SECRETAIRE"),
            Ok(true),
            "La logique DIRECTION existante accorde tous les rôles sauf SUPER_ADMIN"
        );
        assert_eq!(
            check_user_role_conn(&conn, "u-caller", "school-1", "SUPER_ADMIN"),
            Ok(false),
            "DIRECTION ne doit jamais être traité comme SUPER_ADMIN"
        );

        crate::auth_guard::clear_session();
        insert_check_role_user(&conn, "u-prof", "school-1", "ACTIVE", false);
        grant_check_role(&conn, "u-prof", "school-1", "PROFESSEUR");
        crate::auth_guard::establish_local_session(&conn, "u-prof", "school-1").unwrap();

        assert_eq!(
            check_user_role_conn(&conn, "u-prof", "school-1", "PROFESSEUR"),
            Ok(true),
            "La vérification de rôle spécifique doit rester fonctionnelle"
        );
        assert_eq!(
            check_user_role_conn(&conn, "u-prof", "school-1", "DIRECTION"),
            Ok(false),
            "Un PROFESSEUR ne doit pas hériter des droits DIRECTION"
        );
        assert_eq!(
            check_user_role_conn(&conn, "u-prof", "school-1", "SECRETAIRE"),
            Ok(false),
            "Un rôle non détenu doit rester refusé hors DIRECTION"
        );

        crate::auth_guard::clear_session();
    }
}

#[cfg(test)]
mod sync_local_user_tests {
    use super::*;
    use rusqlite::Connection;

    const TOKEN: &str = "verified-user-token";

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO schools (id, name) VALUES
                 ('school-1', 'École Alpha'),
                 ('school-2', 'École Bêta');
             INSERT INTO users (id, email, status) VALUES
                 ('user-1', 'user@orion.test', 'ACTIVE');
             INSERT INTO profiles (id, user_id, school_id, first_name, last_name) VALUES
                 ('profile-user-1', 'user-1', 'school-1', 'Ancien', 'Profil');
             INSERT INTO staff (id, school_id, matricule, nom, prenoms, email, created_at, updated_at) VALUES
                 ('staff-dir', 'school-1', 'ABC-P-0001', 'Responsable', 'École', 'direction@orion.test', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                 ('staff-other', 'school-1', 'ABC-P-0002', 'Autre', 'Personne', 'autre@orion.test', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                 ('staff-school2', 'school-2', 'XYZ-P-0001', 'Autre école', 'Personne', 'autre2@orion.test', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);"
        )
        .unwrap();
        conn
    }

    fn grant(conn: &Connection, role: &str) {
        let role_id: String = conn
            .query_row(
                "SELECT id FROM roles WHERE name = ?1",
                rusqlite::params![role],
                |row| row.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES (?1, 'user-1', 'school-1', ?2)",
            rusqlite::params![format!("ur-{role}"), role_id],
        )
        .unwrap();
    }

    fn start_session(conn: &Connection) {
        crate::auth_guard::clear_session();
        crate::auth_guard::establish_local_session(conn, "user-1", "school-1").unwrap();
    }

    fn input<'a>(
        token: &'a str,
        user_id: &'a str,
        school_id: &'a str,
        staff_id: Option<&'a str>,
        role_name: Option<&'a str>,
    ) -> SyncLocalUserInput<'a> {
        SyncLocalUserInput {
            token: Some(token),
            user_id,
            school_id,
            school_name: "École Alpha Modifiée",
            first_name: Some("Nouveau"),
            last_name: Some("Nom"),
            staff_id,
            role_name,
            short_name: Some("ALPHA"),
            address: Some("1 rue de l'École"),
            city: Some("Ville"),
            country: Some("Pays"),
            phone_primary: None,
            phone_secondary: None,
            school_email: Some("contact@orion.test"),
            website: None,
            currency: Some("XOF"),
            timezone: Some("UTC"),
            logo_url: None,
        }
    }

    fn profile_state(conn: &Connection) -> (String, String, Option<String>) {
        conn.query_row(
            "SELECT first_name, last_name, staff_id FROM profiles WHERE user_id = 'user-1'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
    }

    fn school_exists(conn: &Connection, school_id: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM schools WHERE id = ?1",
            rusqlite::params![school_id],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
            > 0
    }

    fn cleanup() {
        crate::sync::set_sync_access_token(None);
        crate::auth_guard::clear_session();
    }

    #[test]
    fn test_valid_user_is_synced_with_session_identity() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_db();
        grant(&conn, "DIRECTION");
        start_session(&conn);
        crate::sync::set_sync_access_token(Some(TOKEN.to_string()));

        let data = input(
            TOKEN,
            "user-1",
            "school-1",
            Some("staff-other"),
            Some("DIRECTION"),
        );
        sync_local_user_conn(&mut conn, &data).unwrap();

        let (first_name, last_name, staff_id): (String, String, Option<String>) =
            profile_state(&conn);
        assert_eq!(first_name, "Nouveau");
        assert_eq!(last_name, "Nom");
        assert_eq!(staff_id.as_deref(), Some("staff-other"));
        let name: String = conn
            .query_row(
                "SELECT name FROM schools WHERE id = 'school-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(name, "École Alpha Modifiée");
        cleanup();
    }

    #[test]
    fn test_invalid_or_expired_jwt_is_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_db();
        grant(&conn, "DIRECTION");
        start_session(&conn);
        crate::sync::set_sync_access_token(Some(TOKEN.to_string()));

        let data = input(
            "expired-or-forged",
            "user-1",
            "school-1",
            None,
            Some("DIRECTION"),
        );
        let err = sync_local_user_conn(&mut conn, &data).unwrap_err();
        assert!(err.contains("jeton fourni"), "erreur inattendue: {err}");
        assert_eq!(profile_state(&conn).0, "Ancien");
        cleanup();
    }

    #[test]
    fn test_nonexistent_user_cannot_be_created_from_client_payload() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_db();
        crate::sync::set_sync_access_token(Some(TOKEN.to_string()));
        crate::auth_guard::clear_session();

        let data = input(TOKEN, "ghost-user", "school-1", None, None);
        let err = sync_local_user_conn(&mut conn, &data).unwrap_err();
        assert!(err.contains("Non authentifié"), "erreur inattendue: {err}");
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM users WHERE id = 'ghost-user'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        cleanup();
    }

    #[test]
    fn test_wrong_school_is_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_db();
        grant(&conn, "DIRECTION");
        start_session(&conn);
        crate::sync::set_sync_access_token(Some(TOKEN.to_string()));

        let data = input(TOKEN, "user-1", "school-evil", None, Some("DIRECTION"));
        let err = sync_local_user_conn(&mut conn, &data).unwrap_err();
        assert!(
            err.contains("établissement fourni"),
            "erreur inattendue: {err}"
        );
        assert!(!school_exists(&conn, "school-evil"));
        assert_eq!(profile_state(&conn).0, "Ancien");
        cleanup();
    }

    #[test]
    fn test_role_change_attempt_is_ignored() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_db();
        grant(&conn, "DIRECTION");
        start_session(&conn);
        crate::sync::set_sync_access_token(Some(TOKEN.to_string()));

        let data = input(TOKEN, "user-1", "school-1", None, Some("SUPER_ADMIN"));
        sync_local_user_conn(&mut conn, &data).unwrap();

        let super_admin_links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM user_roles ur JOIN roles r ON ur.role_id = r.id
                 WHERE ur.user_id = 'user-1' AND r.name = 'SUPER_ADMIN'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(super_admin_links, 0);
        assert_eq!(profile_state(&conn).2.as_deref(), Some("staff-dir"));
        cleanup();
    }

    #[test]
    fn test_inconsistent_client_identity_is_rejected() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_db();
        grant(&conn, "DIRECTION");
        start_session(&conn);
        crate::sync::set_sync_access_token(Some(TOKEN.to_string()));

        let data = input(TOKEN, "another-user", "school-1", None, Some("DIRECTION"));
        let err = sync_local_user_conn(&mut conn, &data).unwrap_err();
        assert!(
            err.contains("Usurpation d'identité"),
            "erreur inattendue: {err}"
        );
        assert_eq!(profile_state(&conn).0, "Ancien");
        cleanup();
    }

    #[test]
    fn test_connection_loss_preserves_local_account() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_db();
        grant(&conn, "DIRECTION");
        start_session(&conn);
        crate::sync::set_sync_access_token(None);

        let data = input(
            TOKEN,
            "user-1",
            "school-1",
            Some("staff-other"),
            Some("DIRECTION"),
        );
        let err = sync_local_user_conn(&mut conn, &data).unwrap_err();
        assert!(
            err.contains("jeton cloud vérifié absent"),
            "erreur inattendue: {err}"
        );
        assert_eq!(
            profile_state(&conn),
            ("Ancien".to_string(), "Profil".to_string(), None)
        );
        cleanup();
    }

    #[test]
    fn test_reconnect_syncs_only_after_fresh_verified_session() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_db();
        grant(&conn, "DIRECTION");
        crate::sync::set_sync_access_token(None);
        crate::auth_guard::clear_session();

        let data = input(TOKEN, "user-1", "school-1", None, Some("DIRECTION"));
        assert!(sync_local_user_conn(&mut conn, &data).is_err());

        start_session(&conn);
        crate::sync::set_sync_access_token(Some(TOKEN.to_string()));
        sync_local_user_conn(&mut conn, &data).unwrap();

        assert_eq!(profile_state(&conn).0, "Nouveau");
        cleanup();
    }
}

#[cfg(test)]
mod class_statistics_tests {
    use super::*;
    use rusqlite::Connection;

    const SCHOOL: &str = "ped-school";
    const YEAR: &str = "ped-year";
    const CLASS: &str = "ped-class";
    const PERIOD: &str = "ped-period";
    const OTHER_PERIOD: &str = "ped-period-2";
    const MATH: &str = "ped-cs-math";
    const FRENCH: &str = "ped-cs-fr";

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO schools (id, name) VALUES ('ped-school', 'École Test');
             INSERT INTO users (id, email) VALUES ('ped-user', 'ped@orion.test');
             INSERT INTO academic_years (id, school_id, name) VALUES ('ped-year', 'ped-school', '2026-2027');
             INSERT INTO classes (id, school_id, academic_year_id, name) VALUES ('ped-class', 'ped-school', 'ped-year', '6ème A');
             INSERT INTO grading_periods (id, school_id, academic_year_id, name, period_order, created_at, updated_at) VALUES
                 ('ped-period', 'ped-school', 'ped-year', 'Trimestre 1', 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                 ('ped-period-2', 'ped-school', 'ped-year', 'Trimestre 2', 2, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
             INSERT INTO grade_types (id, school_id, name, max_score, created_at, updated_at) VALUES
                 ('ped-gt', 'ped-school', 'Devoir', 20, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
             INSERT INTO subjects (id, school_id, name, code, created_at, updated_at) VALUES
                 ('ped-subject-math', 'ped-school', 'Mathématiques', 'MATH', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                 ('ped-subject-fr', 'ped-school', 'Français', 'FR', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);
             INSERT INTO class_subjects (id, school_id, academic_year_id, class_id, subject_id, coefficient, created_at, updated_at) VALUES
                 ('ped-cs-math', 'ped-school', 'ped-year', 'ped-class', 'ped-subject-math', 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP),
                 ('ped-cs-fr', 'ped-school', 'ped-year', 'ped-class', 'ped-subject-fr', 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP);",
        )
        .unwrap();
        conn
    }

    fn add_enrollment(conn: &Connection, enrollment_id: &str, student_key: &str, status: &str) {
        let student_id = format!("stu-{student_key}");
        conn.execute(
            "INSERT INTO enrollments (id, school_id, academic_year_id, student_id, class_id, status, enrollment_type)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'INITIAL')",
            rusqlite::params![enrollment_id, SCHOOL, YEAR, student_id, CLASS, status],
        )
        .unwrap();
    }

    fn add_student(conn: &Connection, student_key: &str) {
        let student_id = format!("stu-{student_key}");
        let enrollment_id = format!("enr-{student_key}");
        conn.execute(
            "INSERT INTO students (id, school_id, first_name, last_name) VALUES (?1, ?2, ?1, 'Élève')",
            rusqlite::params![student_id, SCHOOL],
        )
        .unwrap();
        add_enrollment(conn, &enrollment_id, student_key, "ACTIVE");
    }

    #[allow(clippy::too_many_arguments)]
    fn add_grade(
        conn: &Connection,
        grade_id: &str,
        student_key: &str,
        subject: &str,
        period: &str,
        score: f64,
        max_score: f64,
        is_absent: i64,
    ) {
        let enrollment_id = format!("enr-{student_key}");
        let student_id = format!("stu-{student_key}");
        conn.execute(
            "INSERT INTO grades (id, school_id, academic_year_id, enrollment_id, student_id, class_subject_id, grading_period_id, grade_type_id, score, max_score, recorded_by, is_absent, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'ped-gt', ?8, ?9, 'ped-user', ?10, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
            rusqlite::params![grade_id, SCHOOL, YEAR, enrollment_id, student_id, subject, period, score, max_score, is_absent],
        )
        .unwrap();
    }

    fn stats(conn: &Connection, period: &str) -> Vec<crate::models::SubjectStats> {
        get_class_statistics_conn(conn, SCHOOL, YEAR, CLASS, period).unwrap()
    }

    fn rate(conn: &Connection, subject: &str) -> f64 {
        stats(conn, PERIOD)
            .into_iter()
            .find(|s| s.class_subject_id == subject)
            .unwrap()
            .success_rate
    }

    fn assert_bounded(stats: &[crate::models::SubjectStats]) {
        for s in stats {
            assert!(
                (0.0..=100.0).contains(&s.success_rate),
                "taux hors bornes pour {}: {}",
                s.subject_name,
                s.success_rate
            );
        }
    }

    fn save_grade(conn: &Connection, score: f64, max_score: f64) -> Result<String, String> {
        save_grade_as(conn, &["DIRECTION"], score, max_score)
    }

    fn save_grade_as(
        conn: &Connection,
        roles: &[&str],
        score: f64,
        max_score: f64,
    ) -> Result<String, String> {
        let roles: Vec<String> = roles.iter().map(|r| r.to_string()).collect();
        upsert_grade_conn(
            conn, SCHOOL, YEAR, "enr-1", "stu-1", MATH, PERIOD, "ped-gt", score, max_score, None,
            None, "ped-user", false, &roles,
        )
    }

    fn test_session(user_id: &str, roles: &[&str]) -> crate::auth_guard::SessionUser {
        crate::auth_guard::SessionUser {
            user_id: user_id.to_string(),
            school_id: SCHOOL.to_string(),
            email: None,
            roles: roles.iter().map(|role| role.to_string()).collect(),
            is_super_admin: roles.contains(&"SUPER_ADMIN"),
        }
    }

    fn link_teacher_profile(conn: &Connection) {
        conn.execute(
            "INSERT INTO staff (id, school_id, nom, prenoms, created_at, updated_at)
             VALUES ('staff-1', ?1, 'Test', 'Enseignant', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
            rusqlite::params![SCHOOL],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO profiles (id, user_id, school_id, staff_id, first_name, last_name)
             VALUES ('profile-1', 'ped-user', ?1, 'staff-1', 'Test', 'Enseignant')",
            rusqlite::params![SCHOOL],
        )
        .unwrap();
    }

    #[test]
    fn test_several_successful_grades_count_as_one_student() {
        let conn = setup_db();
        add_student(&conn, "1");
        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g2", "1", MATH, PERIOD, 18.0, 20.0, 0);
        add_grade(&conn, "g3", "1", MATH, PERIOD, 20.0, 20.0, 0);

        let result = stats(&conn, PERIOD);
        assert_bounded(&result);
        assert_eq!(rate(&conn, MATH), 100.0);
        assert_eq!(
            result
                .iter()
                .find(|s| s.class_subject_id == MATH)
                .unwrap()
                .grade_count,
            3
        );
    }

    #[test]
    fn test_several_failing_grades_count_as_one_student() {
        let conn = setup_db();
        add_student(&conn, "2");
        add_grade(&conn, "g1", "2", MATH, PERIOD, 4.0, 20.0, 0);
        add_grade(&conn, "g2", "2", MATH, PERIOD, 6.0, 20.0, 0);
        add_grade(&conn, "g3", "2", MATH, PERIOD, 8.0, 20.0, 0);

        let result = stats(&conn, PERIOD);
        assert_bounded(&result);
        assert_eq!(rate(&conn, MATH), 0.0);
    }

    #[test]
    fn test_mixed_results_and_exact_threshold() {
        let conn = setup_db();
        for key in ["1", "2", "3"] {
            add_student(&conn, key);
        }
        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g2", "1", MATH, PERIOD, 18.0, 20.0, 0);
        add_grade(&conn, "g3", "2", MATH, PERIOD, 4.0, 20.0, 0);
        add_grade(&conn, "g4", "2", MATH, PERIOD, 6.0, 20.0, 0);
        add_grade(&conn, "g5", "3", MATH, PERIOD, 10.0, 20.0, 0);
        add_grade(&conn, "g6", "3", MATH, PERIOD, 10.0, 20.0, 0);

        let result = stats(&conn, PERIOD);
        assert_bounded(&result);
        assert!((rate(&conn, MATH) - 66.67).abs() < 0.01);
    }

    #[test]
    fn test_students_without_grades_are_not_successful() {
        let conn = setup_db();
        for key in ["1", "2", "3", "4"] {
            add_student(&conn, key);
        }
        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g2", "2", MATH, PERIOD, 12.0, 20.0, 0);

        let result = stats(&conn, PERIOD);
        assert_bounded(&result);
        assert_eq!(rate(&conn, MATH), 50.0);
        assert_eq!(rate(&conn, FRENCH), 0.0);
    }

    #[test]
    fn test_empty_class_returns_zero() {
        let conn = setup_db();

        let result = stats(&conn, PERIOD);
        assert_eq!(result.len(), 2);
        assert_bounded(&result);
        assert!(result.iter().all(|s| s.success_rate == 0.0));
    }

    #[test]
    fn test_each_subject_has_its_own_rate() {
        let conn = setup_db();
        for key in ["1", "2", "3"] {
            add_student(&conn, key);
        }
        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g2", "2", MATH, PERIOD, 8.0, 20.0, 0);
        add_grade(&conn, "g3", "3", MATH, PERIOD, 8.0, 20.0, 0);
        add_grade(&conn, "g4", "1", FRENCH, PERIOD, 4.0, 20.0, 0);
        add_grade(&conn, "g5", "2", FRENCH, PERIOD, 14.0, 20.0, 0);
        add_grade(&conn, "g6", "3", FRENCH, PERIOD, 16.0, 20.0, 0);

        let result = stats(&conn, PERIOD);
        assert_bounded(&result);
        assert!((rate(&conn, MATH) - 33.33).abs() < 0.01);
        assert!((rate(&conn, FRENCH) - 66.67).abs() < 0.01);
    }

    #[test]
    fn test_grades_from_another_period_are_ignored() {
        let conn = setup_db();
        add_student(&conn, "1");
        add_student(&conn, "2");
        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g2", "2", MATH, PERIOD, 8.0, 20.0, 0);
        add_grade(&conn, "g3", "1", MATH, OTHER_PERIOD, 20.0, 20.0, 0);
        add_grade(&conn, "g4", "2", MATH, OTHER_PERIOD, 20.0, 20.0, 0);

        let current = stats(&conn, PERIOD);
        let other = stats(&conn, OTHER_PERIOD);
        assert_bounded(&current);
        assert_bounded(&other);
        assert_eq!(rate(&conn, MATH), 50.0);
        let other_rate = other
            .into_iter()
            .find(|s| s.class_subject_id == MATH)
            .unwrap()
            .success_rate;
        assert_eq!(other_rate, 100.0);
    }

    #[test]
    fn test_absent_counts_as_zero_and_invalid_max_score_is_ignored() {
        let conn = setup_db();
        add_student(&conn, "1");
        add_student(&conn, "2");
        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g2", "1", MATH, PERIOD, 14.0, 20.0, 1);
        add_grade(&conn, "g3", "2", MATH, PERIOD, 20.0, 0.0, 0);

        let result = stats(&conn, PERIOD);
        let math = result.iter().find(|s| s.class_subject_id == MATH).unwrap();
        assert_bounded(&result);
        assert_eq!(math.grade_count, 2);
        assert!((math.class_average.unwrap() - 8.0).abs() < 1e-9);
        assert_eq!(math.min_score, Some(0.0));
        assert_eq!(math.max_score, Some(16.0));
        assert_eq!(math.success_rate, 0.0);
    }

    #[test]
    fn test_inactive_enrollments_are_excluded() {
        let conn = setup_db();
        add_student(&conn, "1");
        add_student(&conn, "2");
        conn.execute(
            "UPDATE enrollments SET status = 'INACTIVE' WHERE id = 'enr-2'",
            [],
        )
        .unwrap();
        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g2", "2", MATH, PERIOD, 8.0, 20.0, 0);

        let result = stats(&conn, PERIOD);
        assert_bounded(&result);
        assert_eq!(rate(&conn, MATH), 100.0);
    }

    #[test]
    fn test_upsert_grade_forces_zero_score_when_absent() {
        let conn = setup_db();
        add_student(&conn, "1");

        let grade_id = upsert_grade_conn(
            &conn,
            SCHOOL,
            YEAR,
            "enr-1",
            "stu-1",
            MATH,
            PERIOD,
            "ped-gt",
            14.0,
            20.0,
            None,
            None,
            "ped-user",
            true,
            &["DIRECTION".to_string()],
        )
        .unwrap();
        let (score, is_absent): (f64, i64) = conn
            .query_row(
                "SELECT score, is_absent FROM grades WHERE id=?1",
                rusqlite::params![grade_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();

        assert_eq!(score, 0.0);
        assert_eq!(is_absent, 1);
        assert_eq!(normalized_grade_score(14.0, true), 0.0);
        assert_eq!(normalized_grade_score(14.0, false), 14.0);
    }

    #[test]
    fn test_absence_is_consistent_across_averages_rankings_stats_and_recap() {
        let conn = setup_db();
        add_student(&conn, "1");
        add_student(&conn, "2");
        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g2", "1", MATH, PERIOD, 14.0, 20.0, 1);
        add_grade(&conn, "g3", "1", FRENCH, PERIOD, 12.0, 20.0, 0);
        add_grade(&conn, "g4", "2", MATH, PERIOD, 10.0, 20.0, 0);
        add_grade(&conn, "g5", "2", MATH, PERIOD, 18.0, 20.0, 1);
        add_grade(&conn, "g6", "2", FRENCH, PERIOD, 14.0, 20.0, 0);

        let averages1 = get_student_averages_conn(&conn, SCHOOL, YEAR, "enr-1", PERIOD).unwrap();
        let math1 = averages1
            .subjects
            .iter()
            .find(|s| s.class_subject_id == MATH)
            .unwrap();
        let fr1 = averages1
            .subjects
            .iter()
            .find(|s| s.class_subject_id == FRENCH)
            .unwrap();
        assert_eq!(math1.grade_count, 2);
        assert!((math1.average.unwrap() - 8.0).abs() < 1e-9);
        assert!((fr1.average.unwrap() - 12.0).abs() < 1e-9);
        assert!((averages1.general_average.unwrap() - 10.0).abs() < 1e-9);
        assert_eq!(averages1.rank, Some(1));

        let rankings = get_class_rankings_conn(&conn, SCHOOL, YEAR, CLASS, PERIOD).unwrap();
        let rank1 = rankings
            .iter()
            .find(|r| r.enrollment_id == "enr-1")
            .unwrap();
        let rank2 = rankings
            .iter()
            .find(|r| r.enrollment_id == "enr-2")
            .unwrap();
        assert_eq!(rank1.rank, 1);
        assert_eq!(rank2.rank, 2);
        assert!((rank1.general_average.unwrap() - 10.0).abs() < 1e-9);
        assert!((rank2.general_average.unwrap() - 9.5).abs() < 1e-9);

        let result = stats(&conn, PERIOD);
        assert_bounded(&result);
        let math_stats = result.iter().find(|s| s.class_subject_id == MATH).unwrap();
        let fr_stats = result
            .iter()
            .find(|s| s.class_subject_id == FRENCH)
            .unwrap();
        assert_eq!(math_stats.grade_count, 4);
        assert!((math_stats.class_average.unwrap() - 6.5).abs() < 1e-9);
        assert_eq!(math_stats.min_score, Some(0.0));
        assert_eq!(math_stats.max_score, Some(16.0));
        assert_eq!(math_stats.success_rate, 0.0);
        assert_eq!(fr_stats.grade_count, 2);
        assert!((fr_stats.class_average.unwrap() - 13.0).abs() < 1e-9);
        assert_eq!(fr_stats.success_rate, 100.0);

        let recap = get_class_notes_recap_conn(&conn, SCHOOL, YEAR, CLASS, PERIOD, None).unwrap();
        let recap1 = recap
            .students
            .iter()
            .find(|s| s.enrollment_id == "enr-1")
            .unwrap();
        let recap2 = recap
            .students
            .iter()
            .find(|s| s.enrollment_id == "enr-2")
            .unwrap();
        assert!((recap1.averages[MATH].unwrap() - 8.0).abs() < 1e-9);
        assert!((recap1.averages[FRENCH].unwrap() - 12.0).abs() < 1e-9);
        assert!((recap2.averages[MATH].unwrap() - 5.0).abs() < 1e-9);
        assert!((recap2.averages[FRENCH].unwrap() - 14.0).abs() < 1e-9);
        assert!((recap1.general_average.unwrap() - 10.0).abs() < 1e-9);
        assert!((recap2.general_average.unwrap() - 9.5).abs() < 1e-9);
        assert_eq!(recap1.rank, 1);
        assert_eq!(recap2.rank, 2);
    }

    #[test]
    fn test_competition_ranks_cover_all_equality_cases() {
        assert_eq!(
            competition_ranks(&[Some(16.0), Some(14.0), Some(12.0)]),
            vec![1, 2, 3]
        );
        assert_eq!(
            competition_ranks(&[Some(16.0), Some(16.0), Some(14.0)]),
            vec![1, 1, 3]
        );
        assert_eq!(
            competition_ranks(&[Some(16.0), Some(16.0), Some(16.0), Some(14.0)]),
            vec![1, 1, 1, 4]
        );
        assert_eq!(
            competition_ranks(&[Some(12.345), Some(12.3449999995), Some(11.0)]),
            vec![1, 1, 3]
        );
        assert_eq!(
            competition_ranks(&[Some(16.0), Some(16.0), Some(16.0)]),
            vec![1, 1, 1]
        );
        assert_eq!(competition_ranks(&[Some(16.0)]), vec![1]);
        assert_eq!(
            competition_ranks(&[Some(14.0), None, Some(16.0)]),
            vec![2, 3, 1]
        );
        assert_eq!(competition_ranks(&[None, None]), vec![0, 0]);
        assert!(competition_ranks(&[]).is_empty());
    }

    #[test]
    fn test_ranking_and_recap_share_competition_ranks() {
        let conn = setup_db();
        for key in ["1", "2", "3", "4", "5", "6", "7"] {
            add_student(&conn, key);
        }
        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g2", "2", MATH, PERIOD, 16.0, 20.0, 0);
        add_grade(&conn, "g3", "3", MATH, PERIOD, 14.0, 20.0, 0);
        add_grade(&conn, "g4", "4", MATH, PERIOD, 12.345, 20.0, 0);
        add_grade(&conn, "g5", "5", MATH, PERIOD, 12.3449999995, 20.0, 0);
        add_grade(&conn, "g6", "6", MATH, PERIOD, 11.0, 20.0, 0);

        let rankings = get_class_rankings_conn(&conn, SCHOOL, YEAR, CLASS, PERIOD).unwrap();
        let recap = get_class_notes_recap_conn(&conn, SCHOOL, YEAR, CLASS, PERIOD, None).unwrap();
        let expected = [
            ("enr-1", 1),
            ("enr-2", 1),
            ("enr-3", 3),
            ("enr-4", 4),
            ("enr-5", 4),
            ("enr-6", 6),
            ("enr-7", 7),
        ];

        for (enrollment_id, rank) in expected {
            let ranking = rankings
                .iter()
                .find(|r| r.enrollment_id == enrollment_id)
                .unwrap();
            let recap_row = recap
                .students
                .iter()
                .find(|s| s.enrollment_id == enrollment_id)
                .unwrap();
            assert_eq!(ranking.rank, rank);
            assert_eq!(recap_row.rank, rank);
        }
    }

    #[test]
    fn test_single_student_class_rank_is_stable() {
        let conn = setup_db();
        add_student(&conn, "1");

        let empty_rankings = get_class_rankings_conn(&conn, SCHOOL, YEAR, CLASS, PERIOD).unwrap();
        let empty_recap =
            get_class_notes_recap_conn(&conn, SCHOOL, YEAR, CLASS, PERIOD, None).unwrap();
        assert_eq!(empty_rankings[0].rank, 0);
        assert_eq!(empty_recap.students[0].rank, 0);

        add_grade(&conn, "g1", "1", MATH, PERIOD, 16.0, 20.0, 0);
        let rankings = get_class_rankings_conn(&conn, SCHOOL, YEAR, CLASS, PERIOD).unwrap();
        let recap = get_class_notes_recap_conn(&conn, SCHOOL, YEAR, CLASS, PERIOD, None).unwrap();
        assert_eq!(rankings[0].rank, 1);
        assert_eq!(recap.students[0].rank, 1);
    }

    #[test]
    fn test_upsert_grade_accepts_valid_grade_and_keeps_sync_mutation() {
        let conn = setup_db();
        add_student(&conn, "1");

        let grade_id = save_grade(&conn, 14.0, 20.0).unwrap();
        let (entity_type, entity_id, operation, payload): (String, String, String, String) = conn.query_row(
            "SELECT entity_type, entity_id, operation, payload FROM pending_mutations ORDER BY rowid DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ).unwrap();
        assert_eq!(entity_type, "grades");
        assert_eq!(entity_id, grade_id);
        assert_eq!(operation, "UPSERT");
        let sync_payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(sync_payload["id"], serde_json::json!(grade_id));
        assert_eq!(sync_payload["score"], serde_json::json!(14.0));

        let updated = save_grade(&conn, 16.0, 20.0).unwrap();
        assert_eq!(updated, grade_id);
        let audit: String = conn.query_row(
            "SELECT new_data FROM audit_logs WHERE action='UPSERT_GRADE' ORDER BY rowid DESC LIMIT 1",
            [],
            |r| r.get(0),
        ).unwrap();
        let audit: serde_json::Value = serde_json::from_str(&audit).unwrap();
        assert_eq!(audit["old_score"], serde_json::json!(14.0));
        assert_eq!(audit["new_score"], serde_json::json!(16.0));
        let mutations: i64 = conn
            .query_row("SELECT COUNT(*) FROM pending_mutations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mutations, 2);
    }

    #[test]
    fn test_upsert_grade_rejects_invalid_scores() {
        let conn = setup_db();
        add_student(&conn, "1");

        assert!(save_grade(&conn, -1.0, 20.0)
            .unwrap_err()
            .contains("comprise entre 0 et 20"));
        assert!(save_grade(&conn, 21.0, 20.0)
            .unwrap_err()
            .contains("comprise entre 0 et 20"));
        assert!(save_grade(&conn, 14.0, 0.0)
            .unwrap_err()
            .contains("strictement supérieur à zéro"));
        assert!(save_grade(&conn, f64::NAN, 20.0)
            .unwrap_err()
            .contains("nombres finis"));
        assert!(save_grade(&conn, f64::INFINITY, 20.0)
            .unwrap_err()
            .contains("nombres finis"));
        assert!(save_grade(&conn, 14.0, f64::NEG_INFINITY)
            .unwrap_err()
            .contains("nombres finis"));
    }

    #[test]
    fn test_upsert_grade_rejects_max_score_mismatch() {
        let conn = setup_db();
        add_student(&conn, "1");

        let err = save_grade(&conn, 7.0, 10.0).unwrap_err();
        assert!(err.contains("barème doit correspondre au type d'évaluation"));
    }

    #[test]
    fn test_upsert_grade_rejects_wrong_student() {
        let conn = setup_db();
        add_student(&conn, "1");
        add_student(&conn, "2");
        let roles = vec!["DIRECTION".to_string()];

        let result = upsert_grade_conn(
            &conn, SCHOOL, YEAR, "enr-1", "stu-2", MATH, PERIOD, "ped-gt", 14.0, 20.0, None, None,
            "ped-user", false, &roles,
        );
        assert!(result.unwrap_err().contains("élève ne correspond pas"));
    }

    #[test]
    fn test_upsert_grade_rejects_wrong_subject() {
        let conn = setup_db();
        add_student(&conn, "1");
        conn.execute(
            "INSERT INTO classes (id, school_id, academic_year_id, name) VALUES ('other-class', ?1, ?2, 'Autre classe')",
            rusqlite::params![SCHOOL, YEAR],
        ).unwrap();
        conn.execute(
            "UPDATE class_subjects SET class_id='other-class' WHERE id=?1",
            rusqlite::params![FRENCH],
        )
        .unwrap();
        let roles = vec!["DIRECTION".to_string()];

        let result = upsert_grade_conn(
            &conn, SCHOOL, YEAR, "enr-1", "stu-1", FRENCH, PERIOD, "ped-gt", 14.0, 20.0, None,
            None, "ped-user", false, &roles,
        );
        assert!(result
            .unwrap_err()
            .contains("n'est pas associée à la classe"));
    }

    #[test]
    fn test_upsert_grade_rejects_wrong_period() {
        let conn = setup_db();
        add_student(&conn, "1");
        conn.execute(
            "INSERT INTO classes (id, school_id, academic_year_id, name) VALUES ('other-class', ?1, ?2, 'Autre classe')",
            rusqlite::params![SCHOOL, YEAR],
        ).unwrap();
        conn.execute(
            "UPDATE grading_periods SET class_id='other-class' WHERE id=?1",
            rusqlite::params![PERIOD],
        )
        .unwrap();
        let roles = vec!["DIRECTION".to_string()];

        let result = upsert_grade_conn(
            &conn, SCHOOL, YEAR, "enr-1", "stu-1", MATH, PERIOD, "ped-gt", 14.0, 20.0, None, None,
            "ped-user", false, &roles,
        );
        assert!(result.unwrap_err().contains("période n'est pas associée"));
    }

    #[test]
    fn test_upsert_grade_rejects_unknown_grade_type() {
        let conn = setup_db();
        add_student(&conn, "1");
        let roles = vec!["DIRECTION".to_string()];

        let result = upsert_grade_conn(
            &conn,
            SCHOOL,
            YEAR,
            "enr-1",
            "stu-1",
            MATH,
            PERIOD,
            "gt-inconnu",
            14.0,
            20.0,
            None,
            None,
            "ped-user",
            false,
            &roles,
        );
        assert!(result.unwrap_err().contains("introuvable"));
    }

    #[test]
    fn test_upsert_grade_rejects_foreign_school() {
        let conn = setup_db();
        add_student(&conn, "1");
        conn.execute(
            "INSERT INTO schools (id, name) VALUES ('other-school', 'Autre école')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE grade_types SET school_id='other-school' WHERE id='ped-gt'",
            [],
        )
        .unwrap();

        assert!(save_grade(&conn, 14.0, 20.0)
            .unwrap_err()
            .contains("n'appartiennent pas à cet établissement"));
    }

    #[test]
    fn test_upsert_grade_rejects_teacher_without_assignment() {
        let conn = setup_db();
        add_student(&conn, "1");
        conn.execute(
            "UPDATE grading_periods SET is_active=1 WHERE id=?1",
            rusqlite::params![PERIOD],
        )
        .unwrap();

        assert!(save_grade_as(&conn, &["PROFESSEUR"], 14.0, 20.0)
            .unwrap_err()
            .contains("ne vous est pas attribuée"));
    }

    #[test]
    fn test_upsert_grade_accepts_assigned_teacher_on_active_period() {
        let conn = setup_db();
        add_student(&conn, "1");
        conn.execute(
            "UPDATE grading_periods SET is_active=1 WHERE id=?1",
            rusqlite::params![PERIOD],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO teacher_assignments (id, school_id, academic_year_id, teacher_id, class_subject_id, created_at, updated_at)
             VALUES ('ta-1', ?1, ?2, 'ped-user', ?3, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
            rusqlite::params![SCHOOL, YEAR, MATH],
        ).unwrap();

        let grade_id = save_grade_as(&conn, &["PROFESSEUR"], 14.0, 20.0).unwrap();
        assert!(!grade_id.is_empty());

        conn.execute("DELETE FROM teacher_assignments WHERE id='ta-1'", [])
            .unwrap();
        conn.execute(
            "INSERT INTO staff (id, school_id, nom, prenoms, created_at, updated_at)
             VALUES ('staff-1', ?1, 'Test', 'Enseignant', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
            rusqlite::params![SCHOOL],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO profiles (id, user_id, school_id, staff_id, first_name, last_name)
             VALUES ('profile-1', 'ped-user', ?1, 'staff-1', 'Test', 'Enseignant')",
            rusqlite::params![SCHOOL],
        )
        .unwrap();
        conn.execute(
            "UPDATE class_subjects SET teacher_id='staff-1' WHERE id=?1",
            rusqlite::params![MATH],
        )
        .unwrap();

        assert!(!save_grade_as(&conn, &["PROFESSEUR"], 15.0, 20.0)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn test_upsert_grade_closed_year_requires_admin() {
        let conn = setup_db();
        add_student(&conn, "1");
        conn.execute(
            "UPDATE academic_years SET status='CLOSED' WHERE id=?1",
            rusqlite::params![YEAR],
        )
        .unwrap();

        assert!(save_grade_as(&conn, &["PROFESSEUR"], 14.0, 20.0)
            .unwrap_err()
            .contains("clôturée ou archivée"));
        assert!(!save_grade(&conn, 14.0, 20.0).unwrap().is_empty());
    }

    #[test]
    fn test_upsert_grade_rejects_secretary_and_super_admin_without_assignment() {
        let conn = setup_db();
        add_student(&conn, "1");
        conn.execute(
            "UPDATE grading_periods SET is_active=1 WHERE id=?1",
            rusqlite::params![PERIOD],
        )
        .unwrap();

        let secretary_err = save_grade_as(&conn, &["SECRETAIRE"], 14.0, 20.0).unwrap_err();
        assert!(
            secretary_err.contains("ne vous est pas attribuée"),
            "erreur inattendue: {secretary_err}"
        );

        let super_admin_err = save_grade_as(&conn, &["SUPER_ADMIN"], 14.0, 20.0).unwrap_err();
        assert!(
            super_admin_err.contains("ne vous est pas attribuée"),
            "erreur inattendue: {super_admin_err}"
        );
    }

    #[test]
    fn test_scoped_pedagogical_teacher_id_restricts_professor() {
        let conn = setup_db();
        link_teacher_profile(&conn);
        let teacher = test_session("ped-user", &["PROFESSEUR"]);

        assert_eq!(
            scoped_pedagogical_teacher_id(&conn, &teacher, SCHOOL, None)
                .unwrap()
                .as_deref(),
            Some("staff-1")
        );
        assert_eq!(
            scoped_pedagogical_teacher_id(&conn, &teacher, SCHOOL, Some("staff-1"))
                .unwrap()
                .as_deref(),
            Some("staff-1")
        );
        assert_eq!(
            scoped_pedagogical_teacher_id(&conn, &teacher, SCHOOL, Some("ped-user"))
                .unwrap()
                .as_deref(),
            Some("staff-1")
        );
        assert!(
            scoped_pedagogical_teacher_id(&conn, &teacher, SCHOOL, Some("staff-autre"))
                .unwrap_err()
                .contains("vos propres affectations")
        );
    }

    #[test]
    fn test_scoped_pedagogical_teacher_id_keeps_school_admin_scope() {
        let conn = setup_db();
        let direction = test_session("dir-user", &["DIRECTION"]);
        let secretary = test_session("sec-user", &["SECRETAIRE"]);

        assert_eq!(
            scoped_pedagogical_teacher_id(&conn, &direction, SCHOOL, None).unwrap(),
            None
        );
        assert_eq!(
            scoped_pedagogical_teacher_id(&conn, &secretary, SCHOOL, Some("staff-autre"))
                .unwrap()
                .as_deref(),
            Some("staff-autre")
        );
    }

    #[test]
    fn test_scoped_pedagogical_teacher_id_denies_super_admin_without_local_role() {
        let conn = setup_db();
        let super_admin = test_session("cloud-user", &["SUPER_ADMIN"]);
        assert!(
            scoped_pedagogical_teacher_id(&conn, &super_admin, SCHOOL, None)
                .unwrap_err()
                .contains("aucune fiche professeur")
        );
    }

    #[test]
    fn test_get_teacher_assignments_resolves_staff_and_user_ids() {
        let conn = setup_db();
        conn.execute(
            "INSERT INTO staff (id, school_id, nom, prenoms, created_at, updated_at)
             VALUES ('staff-prof', ?1, 'Dupont', 'Jean', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
            rusqlite::params![SCHOOL],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO profiles (id, user_id, school_id, staff_id, first_name, last_name)
             VALUES ('profile-prof', 'ped-user', ?1, 'staff-prof', 'Jean', 'Dupont')",
            rusqlite::params![SCHOOL],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO teacher_assignments (id, school_id, academic_year_id, teacher_id, class_subject_id, created_at, updated_at)
             VALUES ('ta-prof', ?1, ?2, 'ped-user', ?3, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
            rusqlite::params![SCHOOL, YEAR, MATH],
        ).unwrap();

        let by_user = get_teacher_assignments_conn(&conn, SCHOOL, YEAR, "ped-user").unwrap();
        assert_eq!(by_user.len(), 1);
        assert_eq!(by_user[0].teacher_name.as_deref(), Some("Jean Dupont"));
        assert_eq!(by_user[0].class_subject_id, MATH);

        let by_staff = get_teacher_assignments_conn(&conn, SCHOOL, YEAR, "staff-prof").unwrap();
        assert_eq!(by_staff.len(), 1);
        assert_eq!(by_staff[0].teacher_id, "ped-user");
    }

    #[test]
    fn test_upsert_grade_rolls_back_when_audit_fails() {
        let conn = setup_db();
        add_student(&conn, "1");
        conn.execute_batch(
            "CREATE TRIGGER fail_grade_audit BEFORE INSERT ON audit_logs
             BEGIN SELECT RAISE(ABORT, 'audit indisponible'); END;",
        )
        .unwrap();

        let err = save_grade(&conn, 14.0, 20.0).unwrap_err();
        assert!(err.contains("journaliser"));
        let grades: i64 = conn
            .query_row("SELECT COUNT(*) FROM grades", [], |r| r.get(0))
            .unwrap();
        let mutations: i64 = conn
            .query_row("SELECT COUNT(*) FROM pending_mutations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(grades, 0);
        assert_eq!(mutations, 0);
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use rusqlite::Connection;

    fn setup_import_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::run_migrations(&conn).unwrap();
        conn.execute(
            "INSERT INTO schools (id, name, short_name) VALUES ('school-imp', 'Collège Orion', 'ORION')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO academic_years (id, school_id, name, status, is_current)
             VALUES ('ay-imp', 'school-imp', '2026-2027', 'ACTIVE', 1)",
            [],
        )
        .unwrap();
        crate::commands::set_test_license_public_key_pem(Some(
            crate::test_keys::TEST_RSA_PUBLIC_KEY_A,
        ));
        crate::commands::set_test_device_identifier(Some("device-test"));
        let now = chrono::Utc::now();
        let starts = (now - chrono::Duration::days(1)).to_rfc3339();
        let expires = (now + chrono::Duration::days(30)).to_rfc3339();
        let iat = now.timestamp();
        let claims = crate::commands::LicenseClaims {
            iss: "orion-license".to_string(),
            sub: "lic-imp".to_string(),
            license_id: "lic-imp".to_string(),
            school_id: "school-imp".to_string(),
            license_key: "ORION-TEST-IMP".to_string(),
            status: "ACTIVE".to_string(),
            starts_at: Some(starts.clone()),
            expires_at: Some(expires.clone()),
            is_current: true,
            max_devices: 5,
            device_id: "11111111-1111-4111-8111-111111111111".to_string(),
            device_identifier: "device-test".to_string(),
            jti: Some("jti-imp".to_string()),
            iat,
            exp: iat + 7 * 24 * 60 * 60,
        };
        let header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
        let key = jsonwebtoken::EncodingKey::from_rsa_pem(
            crate::test_keys::TEST_RSA_PRIVATE_KEY_A.as_bytes(),
        )
        .unwrap();
        let token = jsonwebtoken::encode(&header, &claims, &key).unwrap();
        conn.execute(
            "INSERT INTO licenses (id, school_id, license_key, status, starts_at, expires_at, max_devices, is_current, signed_token)
             VALUES ('lic-imp', 'school-imp', 'ORION-TEST-IMP', 'ACTIVE', ?1, ?2, 5, 1, ?3)",
            rusqlite::params![starts, expires, token],
        )
        .unwrap();

        conn.execute_batch(
            "INSERT INTO users (id, email, status) VALUES
                 ('u-dir-imp', 'dir@imp.tg', 'ACTIVE'),
                 ('u-prof-imp', 'prof@imp.tg', 'ACTIVE');
             INSERT INTO user_roles (id, user_id, school_id, role_id) VALUES
                 ('ur-dir-imp', 'u-dir-imp', 'school-imp', 'role_dir'),
                 ('ur-prof-imp', 'u-prof-imp', 'school-imp', 'role_prof');",
        )
        .unwrap();
        crate::auth_guard::establish_local_session(&conn, "u-dir-imp", "school-imp").unwrap();
        conn
    }

    fn sample_staff_row(row_number: usize, nom: &str, prenoms: &str, matricule: Option<&str>) -> StaffImportRow {
        StaffImportRow {
            row_number,
            matricule: matricule.map(str::to_string),
            nom: nom.to_string(),
            prenoms: prenoms.to_string(),
            sexe: Some("M".to_string()),
            date_naissance: Some("1985-04-12".to_string()),
            lieu_naissance: Some("Lomé".to_string()),
            nationalite: Some("Togolaise".to_string()),
            situation_matrimoniale: None,
            nombre_enfants: Some(2),
            telephone_principal: Some("0022890112233".to_string()),
            telephone_secondaire: None,
            email: Some(format!("{}@imp.tg", prenoms.to_lowercase())),
            adresse: None,
            type_personnel: Some("Enseignant".to_string()),
            fonction: Some("Professeur".to_string()),
            statut_professionnel: None,
            categorie: None,
            grade: None,
            diplome_academique: None,
            diplome_professionnel: None,
            specialite: None,
            date_recrutement: None,
            matiere_principale: Some("Mathématiques".to_string()),
            volume_horaire_hebdo: Some(18.0),
            est_prof_principal: true,
            est_responsable_classe: false,
            statut_administratif: Some("Actif".to_string()),
            est_actif: Some(true),
            observations: None,
        }
    }

    #[test]
    fn test_import_staff_batch_rbac_create_skip_and_update() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_import_db();

        // 1. Un PROFESSEUR ne peut pas importer en masse
        crate::auth_guard::establish_local_session(&conn, "u-prof-imp", "school-imp").unwrap();
        let forbidden = import_staff_batch_conn(
            &mut conn,
            "school-imp",
            &[sample_staff_row(2, "Mensah", "Koffi", None)],
            "skip",
        );
        assert!(forbidden.is_err());

        // 2. DIRECTION importe 2 fiches (1 avec auto-matricule, 1 explicite)
        crate::auth_guard::establish_local_session(&conn, "u-dir-imp", "school-imp").unwrap();
        let rep1 = import_staff_batch_conn(
            &mut conn,
            "school-imp",
            &[
                sample_staff_row(2, "Mensah", "Koffi", None),
                sample_staff_row(3, "Adjo", "Amina", Some("PER-0099")),
            ],
            "skip",
        )
        .unwrap();
        assert_eq!(rep1.created, 2);
        assert_eq!(rep1.updated, 0);
        assert_eq!(rep1.errors.len(), 0);

        let mat1: String = conn
            .query_row("SELECT matricule FROM staff WHERE nom = 'Mensah'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mat1, "PER-0001");

        // 3. Ré-import en mode skip -> ignoré ; en mode update -> mis à jour et ré-enqueué
        let rep_skip = import_staff_batch_conn(
            &mut conn,
            "school-imp",
            &[sample_staff_row(2, "Mensah", "Koffi", Some("PER-0001"))],
            "skip",
        )
        .unwrap();
        assert_eq!(rep_skip.skipped, 1);

        let mut updated_row = sample_staff_row(2, "Mensah", "Koffi", Some("PER-0001"));
        updated_row.fonction = Some("Censeur".to_string());
        let rep_upd = import_staff_batch_conn(&mut conn, "school-imp", &[updated_row], "update").unwrap();
        assert_eq!(rep_upd.updated, 1);

        let new_fn: String = conn
            .query_row("SELECT fonction FROM staff WHERE matricule = 'PER-0001'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(new_fn, "Censeur");

        let queued_staff: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations WHERE entity_type = 'staff' AND school_id = 'school-imp'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(queued_staff, 3);
    }

    #[test]
    fn test_import_classes_batch_creates_structure_and_links_teacher() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_import_db();

        import_staff_batch_conn(
            &mut conn,
            "school-imp",
            &[sample_staff_row(2, "Mensah", "Koffi", Some("PER-0001"))],
            "skip",
        )
        .unwrap();

        let rows = vec![
            ClassImportRow {
                row_number: 2,
                name: "6ème A".to_string(),
                section_name: Some("Collège".to_string()),
                level_name: Some("6ème".to_string()),
                series_name: None,
                homeroom_teacher_ref: Some("PER-0001".to_string()),
            },
            ClassImportRow {
                row_number: 3,
                name: "Tle D1".to_string(),
                section_name: Some("Lycée".to_string()),
                level_name: Some("Terminale".to_string()),
                series_name: Some("D".to_string()),
                homeroom_teacher_ref: Some("koffi@imp.tg".to_string()),
            },
            ClassImportRow {
                row_number: 4,
                name: "Classe Invalide".to_string(),
                section_name: Some("Collège".to_string()),
                level_name: Some("5ème".to_string()),
                series_name: None,
                homeroom_teacher_ref: Some("PROF-INEXISTANT".to_string()),
            },
        ];

        let report = import_classes_batch_conn(&mut conn, "school-imp", "ay-imp", &rows, "skip").unwrap();
        assert_eq!(report.created, 2);
        assert_eq!(report.sections_created, 2);
        assert_eq!(report.levels_created, 2);
        assert_eq!(report.series_created, 1);
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].reason.contains("introuvable"));

        let (lvl_id, ser_id, teacher_id): (Option<String>, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT level_id, series_id, homeroom_teacher_id FROM classes WHERE name = 'Tle D1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert!(lvl_id.is_some());
        assert!(ser_id.is_some());
        assert!(teacher_id.is_some());
    }

    #[test]
    fn test_import_subjects_batch_creates_subjects_assigns_teacher_and_enqueues() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_import_db();

        import_staff_batch_conn(
            &mut conn,
            "school-imp",
            &[sample_staff_row(2, "Mensah", "Koffi", Some("PER-0001"))],
            "skip",
        )
        .unwrap();
        import_classes_batch_conn(
            &mut conn,
            "school-imp",
            "ay-imp",
            &[ClassImportRow {
                row_number: 2,
                name: "6ème A".to_string(),
                section_name: Some("Collège".to_string()),
                level_name: Some("6ème".to_string()),
                series_name: None,
                homeroom_teacher_ref: None,
            }],
            "skip",
        )
        .unwrap();

        let rows = vec![
            SubjectImportRow {
                row_number: 2,
                subject_name: "Mathématiques".to_string(),
                subject_code: Some("MATH".to_string()),
                class_name: "6ème A".to_string(),
                coefficient: 4.0,
                weekly_hours: Some(5.0),
                subject_type: Some("Fondamentale".to_string()),
                is_mandatory: Some(true),
                teacher_ref: Some("PER-0001".to_string()),
                color: Some("#2383e2".to_string()),
            },
            SubjectImportRow {
                row_number: 3,
                subject_name: "Physique Chimie".to_string(),
                subject_code: None,
                class_name: "6ème A".to_string(),
                coefficient: 3.0,
                weekly_hours: None,
                subject_type: None,
                is_mandatory: Some(false),
                teacher_ref: Some("koffi@imp.tg".to_string()),
                color: None,
            },
            SubjectImportRow {
                row_number: 4,
                subject_name: "SVT".to_string(),
                subject_code: Some("SVT".to_string()),
                class_name: "Classe Inconnue".to_string(),
                coefficient: 2.0,
                weekly_hours: None,
                subject_type: None,
                is_mandatory: Some(true),
                teacher_ref: None,
                color: None,
            },
        ];

        let report =
            import_subjects_batch_conn(&mut conn, "school-imp", "ay-imp", &rows, "skip").unwrap();
        assert_eq!(report.created, 2);
        assert_eq!(report.subjects_created, 2);
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].reason.contains("introuvable"));

        let list = get_all_class_subjects_conn(&conn, "school-imp", "ay-imp").unwrap();
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|cs| cs.teacher_id.is_some()));

        let ta_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations WHERE entity_type = 'teacher_assignments'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ta_count, 2);

        let update_report = import_subjects_batch_conn(
            &mut conn,
            "school-imp",
            "ay-imp",
            &[SubjectImportRow {
                row_number: 2,
                subject_name: "Mathématiques".to_string(),
                subject_code: Some("MATH".to_string()),
                class_name: "6ème A".to_string(),
                coefficient: 5.0,
                weekly_hours: Some(6.0),
                subject_type: Some("Fondamentale".to_string()),
                is_mandatory: Some(true),
                teacher_ref: Some("PER-0001".to_string()),
                color: None,
            }],
            "update",
        )
        .unwrap();
        assert_eq!(update_report.updated, 1);

        let new_coef: f64 = conn
            .query_row(
                "SELECT cs.coefficient FROM class_subjects cs
                 JOIN subjects s ON cs.subject_id = s.id
                 WHERE s.name = 'Mathématiques'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(new_coef, 5.0);
    }

    #[test]
    fn test_import_students_batch_creates_enrolls_updates_and_enqueues_history() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_import_db();

        import_classes_batch_conn(
            &mut conn,
            "school-imp",
            "ay-imp",
            &[
                ClassImportRow {
                    row_number: 2,
                    name: "6ème A".to_string(),
                    section_name: Some("Collège".to_string()),
                    level_name: Some("6ème".to_string()),
                    series_name: None,
                    homeroom_teacher_ref: None,
                },
                ClassImportRow {
                    row_number: 3,
                    name: "5ème A".to_string(),
                    section_name: Some("Collège".to_string()),
                    level_name: Some("5ème".to_string()),
                    series_name: None,
                    homeroom_teacher_ref: None,
                },
            ],
            "skip",
        )
        .unwrap();

        let rows = vec![
            StudentImportRow {
                row_number: 2,
                matricule: Some("EL-0001".to_string()),
                last_name: "Agbo".to_string(),
                first_name: "Kossi".to_string(),
                gender: Some("M".to_string()),
                birth_date: Some("2012-03-21".to_string()),
                birth_place: Some("Lomé".to_string()),
                class_name: "6ème A".to_string(),
                enrollment_type: Some("NEW".to_string()),
                address: Some("Tokoin".to_string()),
                phone: Some("0022890123456".to_string()),
                parent_name: Some("Agbo Kokou".to_string()),
                parent_phone: Some("0022891000000".to_string()),
                parent_email: Some("parent@imp.tg".to_string()),
                blood_type: Some("O+".to_string()),
                medical_notes: None,
            },
            StudentImportRow {
                row_number: 3,
                matricule: None,
                last_name: "Lawson".to_string(),
                first_name: "Afi".to_string(),
                gender: Some("F".to_string()),
                birth_date: Some("2012-09-10".to_string()),
                birth_place: None,
                class_name: "6ème A".to_string(),
                enrollment_type: Some("TRANSFER".to_string()),
                address: None,
                phone: None,
                parent_name: None,
                parent_phone: None,
                parent_email: None,
                blood_type: None,
                medical_notes: None,
            },
            StudentImportRow {
                row_number: 4,
                matricule: Some("EL-ERR".to_string()),
                last_name: "Erreur".to_string(),
                first_name: "Test".to_string(),
                gender: Some("M".to_string()),
                birth_date: None,
                birth_place: None,
                class_name: "Classe Absente".to_string(),
                enrollment_type: Some("NEW".to_string()),
                address: None,
                phone: None,
                parent_name: None,
                parent_phone: None,
                parent_email: None,
                blood_type: None,
                medical_notes: None,
            },
        ];

        let report =
            import_students_batch_conn(&mut conn, "school-imp", "ay-imp", &rows, "skip").unwrap();
        assert_eq!(report.created, 2);
        assert_eq!(report.enrollments_created, 2);
        assert_eq!(report.errors.len(), 1);

        let exported = get_students_export_conn(&conn, "school-imp", "ay-imp").unwrap();
        assert_eq!(exported.len(), 2);
        let kossi = exported.iter().find(|s| s.matricule.as_deref() == Some("EL-0001")).unwrap();
        assert_eq!(kossi.phone.as_deref(), Some("0022890123456"));
        assert_eq!(kossi.class_name.as_deref(), Some("6ème A"));

        let hist_mutations: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations WHERE entity_type = 'enrollment_history'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(hist_mutations, 2);

        let update_report = import_students_batch_conn(
            &mut conn,
            "school-imp",
            "ay-imp",
            &[StudentImportRow {
                row_number: 2,
                matricule: Some("EL-0001".to_string()),
                last_name: "Agbo".to_string(),
                first_name: "Kossi".to_string(),
                gender: Some("M".to_string()),
                birth_date: Some("2012-03-21".to_string()),
                birth_place: Some("Lomé".to_string()),
                class_name: "5ème A".to_string(),
                enrollment_type: Some("REPEAT".to_string()),
                address: None,
                phone: None,
                parent_name: None,
                parent_phone: None,
                parent_email: None,
                blood_type: None,
                medical_notes: None,
            }],
            "update",
        )
        .unwrap();
        assert_eq!(update_report.updated, 1);

        let updated_class: String = conn
            .query_row(
                "SELECT c.name FROM enrollments e
                 JOIN students s ON e.student_id = s.id
                 JOIN classes c ON e.class_id = c.id
                 WHERE s.matricule = 'EL-0001'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updated_class, "5ème A");
    }

    #[test]
    fn test_import_fees_batch_creates_updates_and_validates_class_scope() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_import_db();

        import_classes_batch_conn(
            &mut conn,
            "school-imp",
            "ay-imp",
            &[ClassImportRow {
                row_number: 2,
                name: "6ème A".to_string(),
                section_name: Some("Collège".to_string()),
                level_name: Some("6ème".to_string()),
                series_name: None,
                homeroom_teacher_ref: None,
            }],
            "skip",
        )
        .unwrap();

        let rows = vec![
            FeeImportRow {
                row_number: 2,
                name: "Inscription".to_string(),
                amount: 15000,
                fee_type: Some("INSCRIPTION".to_string()),
                applies_to: Some("ALL".to_string()),
                class_name: None,
                level: None,
                due_date: Some("2026-10-15".to_string()),
                is_mandatory: Some(true),
            },
            FeeImportRow {
                row_number: 3,
                name: "Scolarité 6ème".to_string(),
                amount: 45000,
                fee_type: Some("SCOLARITE".to_string()),
                applies_to: Some("CLASS".to_string()),
                class_name: Some("6ème A".to_string()),
                level: None,
                due_date: None,
                is_mandatory: Some(true),
            },
            FeeImportRow {
                row_number: 4,
                name: "Tarif Invalide".to_string(),
                amount: 20000,
                fee_type: None,
                applies_to: Some("CLASS".to_string()),
                class_name: Some("Classe Inconnue".to_string()),
                level: None,
                due_date: None,
                is_mandatory: Some(true),
            },
        ];

        let report = import_fees_batch_conn(&mut conn, "school-imp", "ay-imp", &rows, "skip").unwrap();
        assert_eq!(report.created, 2);
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].reason.contains("introuvable"));

        let queued_fees: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_mutations WHERE entity_type = 'fee_structures'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(queued_fees, 2);

        let update_report = import_fees_batch_conn(
            &mut conn,
            "school-imp",
            "ay-imp",
            &[FeeImportRow {
                row_number: 2,
                name: "Inscription".to_string(),
                amount: 18000,
                fee_type: Some("INSCRIPTION".to_string()),
                applies_to: Some("ALL".to_string()),
                class_name: None,
                level: None,
                due_date: Some("2026-10-30".to_string()),
                is_mandatory: Some(false),
            }],
            "update",
        )
        .unwrap();
        assert_eq!(update_report.updated, 1);

        let new_amount: i64 = conn
            .query_row(
                "SELECT amount FROM fee_structures WHERE name = 'Inscription'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(new_amount, 18000);
    }

    #[test]
    fn test_import_library_batch_creates_categories_books_copies_and_updates() {
        let _guard = crate::auth_guard::lock_test_session();
        let mut conn = setup_import_db();

        let rows = vec![
            crate::library::LibraryBookImportRow {
                row_number: 2,
                title: "Les Misérables".to_string(),
                isbn: Some("9782253096337".to_string()),
                author: Some("Victor Hugo".to_string()),
                category_name: Some("Roman Classique".to_string()),
                publisher: Some("Gallimard".to_string()),
                publication_year: Some(1862),
                language: Some("Français".to_string()),
                edition: Some("Poche".to_string()),
                pages: Some(512),
                shelf_location: Some("A-1".to_string()),
                is_reference: Some(false),
                copies_count: Some(3),
                description: None,
            },
            crate::library::LibraryBookImportRow {
                row_number: 3,
                title: "Dictionnaire Larousse".to_string(),
                isbn: None,
                author: Some("Collectif".to_string()),
                category_name: Some("Roman Classique".to_string()),
                publisher: None,
                publication_year: Some(2025),
                language: Some("Français".to_string()),
                edition: None,
                pages: Some(1800),
                shelf_location: Some("REF-1".to_string()),
                is_reference: Some(true),
                copies_count: Some(2),
                description: Some("Consultation sur place uniquement".to_string()),
            },
        ];

        let report =
            crate::library::import_library_batch_conn(&mut conn, "school-imp", &rows, "skip")
                .unwrap();
        assert_eq!(report.created, 2);
        assert_eq!(report.categories_created, 1);
        assert_eq!(report.copies_created, 5);
        assert_eq!(report.errors.len(), 0);

        let copies: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM library_copies WHERE school_id = 'school-imp'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(copies, 5);

        let update_report = crate::library::import_library_batch_conn(
            &mut conn,
            "school-imp",
            &[crate::library::LibraryBookImportRow {
                row_number: 2,
                title: "Les Misérables (Édition intégrale)".to_string(),
                isbn: Some("9782253096337".to_string()),
                author: Some("Victor Hugo".to_string()),
                category_name: Some("Roman Classique".to_string()),
                publisher: Some("Gallimard".to_string()),
                publication_year: Some(1862),
                language: Some("Français".to_string()),
                edition: Some("Folio".to_string()),
                pages: Some(520),
                shelf_location: Some("A-2".to_string()),
                is_reference: Some(false),
                copies_count: Some(3),
                description: None,
            }],
            "update",
        )
        .unwrap();
        assert_eq!(update_report.updated, 1);
        assert_eq!(update_report.copies_created, 0);

        let total_copies_after_update: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM library_copies WHERE school_id = 'school-imp'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(total_copies_after_update, 5);
    }
}
