-- ============================================================================
-- PHASE 2 (EXÉCUTION TRANSACTONNELLE & IDEMPOTENTE)
-- Réinitialisation complète des données de développement avant commercialisation
-- Tout en préservant intégralement le(s) compte(s) SUPER_ADMIN et le référentiel roles.
-- ----------------------------------------------------------------------------
-- PROCÉDURE OBLIGATOIRE :
--   1. Faire une sauvegarde complète (Dashboard Supabase > Backups ou pg_dump).
--   2. Exécuter d'abord dev_reset_preflight_dry_run.sql et valider le rapport.
--   3. Remplacer ci-dessous v_confirm_phrase par 'CONFIRMER_RAZ_DEV_ORION'.
--   4. Exécuter ce script en une seule passe dans le SQL Editor Supabase.
--   5. Vider ensuite les buckets Storage 'staff-photos' et 'student-photos'
--      depuis Dashboard > Storage (Empty bucket) ou via l'API Storage.
-- ============================================================================

BEGIN;

DO $$
DECLARE
  -- ⚠️ SÉCURITÉ ANTI-ERREUR : remplacer par 'CONFIRMER_RAZ_DEV_ORION' pour exécuter réellement
  v_confirm_phrase TEXT := 'CONFIRMER_RAZ_DEV_ORION';

  v_sa_role_id TEXT;
  v_sa_user_ids TEXT[];
  v_ready_sa_count INT;
  v_non_null_sa_count INT;
  v_table TEXT;
  v_deleted_rows BIGINT;

  -- Ordre strict des enfants vers les parents (basé sur delete_school_cascade + modules complets)
  v_business_tables TEXT[] := ARRAY[
    'library_returns',
    'library_penalties',
    'library_reservations',
    'library_loans',
    'library_copies',
    'library_readers',
    'library_books',
    'library_categories',
    'library_settings',
    'grades',
    'teacher_assignments',
    'class_subjects',
    'grading_periods',
    'grade_types',
    'subjects',
    'payments',
    'fee_structures',
    'enrollment_history',
    'enrollments',
    'timetable_slots',
    'classes',
    'students',
    'staff',
    'series',
    'levels',
    'sections',
    'academic_years',
    'audit_logs',
    'devices',
    'licenses'
  ];

  v_residual_table RECORD;
  v_residual_count BIGINT;
BEGIN
  -- 1. Confirmation explicite obligatoire
  IF v_confirm_phrase <> 'CONFIRMER_RAZ_DEV_ORION' THEN
    RAISE EXCEPTION
      'Réinitialisation bloquée : définissez v_confirm_phrase := ''CONFIRMER_RAZ_DEV_ORION'' après sauvegarde et dry-run.';
  END IF;

  -- 2. Vérification stricte du schéma (migration 20261201000000 requise)
  IF to_regprocedure('public.enforce_user_roles_null_school_super_admin()') IS NULL
     OR NOT EXISTS (
       SELECT 1 FROM information_schema.columns
       WHERE table_schema = 'public' AND table_name = 'profiles'
         AND column_name = 'school_id' AND is_nullable = 'YES'
     ) THEN
    RAISE EXCEPTION
      'Prérequis manquant : appliquez d''abord supabase/migrations/20261201000000_detach_super_admin_from_school.sql.';
  END IF;

  -- 3. Vérification de l'existence d'au moins un SUPER_ADMIN global sain
  SELECT id::text INTO v_sa_role_id
  FROM public.roles
  WHERE UPPER(name) = 'SUPER_ADMIN'
  LIMIT 1;

  IF v_sa_role_id IS NULL THEN
    RAISE EXCEPTION 'Référentiel public.roles corrompu : rôle SUPER_ADMIN introuvable.';
  END IF;

  SELECT COUNT(*) INTO v_non_null_sa_count
  FROM public.user_roles ur
  WHERE ur.role_id::text = v_sa_role_id
    AND ur.school_id IS NOT NULL;

  IF v_non_null_sa_count > 0 THEN
    RAISE EXCEPTION
      'Sécurité : % attribution(s) SUPER_ADMIN ont encore un school_id non nul. Exécutez la migration de détachement avant toute purge.',
      v_non_null_sa_count;
  END IF;

  SELECT
    COALESCE(array_agg(DISTINCT au.id::text), ARRAY[]::text[]),
    COUNT(DISTINCT au.id) FILTER (
      WHERE pu.status = 'ACTIVE'
        AND ur.school_id IS NULL
        AND p.id IS NOT NULL
        AND p.school_id IS NULL
        AND p.deleted_at IS NULL
        AND EXISTS (SELECT 1 FROM auth.identities ai WHERE ai.user_id = au.id)
    )
  INTO v_sa_user_ids, v_ready_sa_count
  FROM auth.users au
  JOIN public.user_roles ur ON ur.user_id::text = au.id::text AND ur.role_id::text = v_sa_role_id
  LEFT JOIN public.users pu ON pu.id::text = au.id::text
  LEFT JOIN public.profiles p ON p.user_id::text = au.id::text;

  IF v_ready_sa_count < 1 OR COALESCE(array_length(v_sa_user_ids, 1), 0) < 1 THEN
    RAISE EXCEPTION
      'Sécurité : aucun compte SUPER_ADMIN global complet et actif détecté (auth.users + identity + public.users ACTIVE + profile global + role). Réinitialisation annulée.';
  END IF;

  RAISE NOTICE 'Pré-contrôles OK. Comptes SUPER_ADMIN protégés : %', array_to_string(v_sa_user_ids, ', ');

  -- 4. Suppression ordonnée de toutes les tables métier, licences, appareils et journaux
  FOREACH v_table IN ARRAY v_business_tables LOOP
    BEGIN
      EXECUTE format('DELETE FROM public.%I', v_table);
      GET DIAGNOSTICS v_deleted_rows = ROW_COUNT;
      RAISE NOTICE 'Purge public.% : % ligne(s) supprimée(s)', v_table, v_deleted_rows;
    EXCEPTION
      WHEN undefined_table THEN
        RAISE NOTICE 'Table public.% absente sur cette instance (ignorée)', v_table;
    END;
  END LOOP;

  -- 5. Rôles scolaires uniquement (le rôle global SUPER_ADMIN reste intact)
  DELETE FROM public.user_roles ur
  WHERE ur.role_id::text <> v_sa_role_id
     OR ur.school_id IS NOT NULL;
  GET DIAGNOSTICS v_deleted_rows = ROW_COUNT;
  RAISE NOTICE 'Purge public.user_roles (hors SUPER_ADMIN global) : % ligne(s)', v_deleted_rows;

  -- 6. Profils rattachés à une école ou n'appartenant pas au SUPER_ADMIN protégé
  DELETE FROM public.profiles p
  WHERE p.school_id IS NOT NULL
     OR NOT (p.user_id::text = ANY(v_sa_user_ids));
  GET DIAGNOSTICS v_deleted_rows = ROW_COUNT;
  RAISE NOTICE 'Purge public.profiles (hors profils globaux SUPER_ADMIN) : % ligne(s)', v_deleted_rows;

  -- 7. Tous les établissements (y compris ORION-ADMIN et écoles de test)
  DELETE FROM public.schools;
  GET DIAGNOSTICS v_deleted_rows = ROW_COUNT;
  RAISE NOTICE 'Purge public.schools : % établissement(s) supprimé(s)', v_deleted_rows;

  -- 8. Utilisateurs métier dans public.users (hors SUPER_ADMIN)
  DELETE FROM public.users u
  WHERE NOT (u.id::text = ANY(v_sa_user_ids));
  GET DIAGNOSTICS v_deleted_rows = ROW_COUNT;
  RAISE NOTICE 'Purge public.users (hors SUPER_ADMIN) : % utilisateur(s)', v_deleted_rows;

  -- 9. Comptes Auth de développement dans auth.users (cascade vers auth.identities / sessions / tokens)
  DELETE FROM auth.users au
  WHERE NOT (au.id::text = ANY(v_sa_user_ids));
  GET DIAGNOSTICS v_deleted_rows = ROW_COUNT;
  RAISE NOTICE 'Purge auth.users (hors SUPER_ADMIN) : % compte(s)', v_deleted_rows;

  -- 10. Contrôle dynamique final : alerter si une autre table publique non-référentiel reste non vide
  FOR v_residual_table IN
    SELECT tablename
    FROM pg_tables
    WHERE schemaname = 'public'
      AND tablename NOT IN (
        'roles',
        'users',
        'profiles',
        'user_roles',
        'schema_migrations',
        'supabase_migrations'
      )
    ORDER BY tablename
  LOOP
    EXECUTE format('SELECT COUNT(*) FROM public.%I', v_residual_table.tablename)
      INTO v_residual_count;
    IF v_residual_count > 0 THEN
      RAISE EXCEPTION
        'Contrôle post-purge : la table public.% contient encore % ligne(s). Transaction annulée.',
        v_residual_table.tablename, v_residual_count;
    END IF;
  END LOOP;
END $$;

COMMIT;

-- ============================================================================
-- RAPPORT FINAL CONSOLIDÉ DE VÉRIFICATION POST-RÉINITIALISATION
-- ============================================================================
WITH post_counts AS (
  SELECT 1 AS ordre, '1. Compteurs' AS section, 'schools_restantes' AS element, (SELECT COUNT(*)::text FROM public.schools) AS valeur
  UNION ALL SELECT 2, '1. Compteurs', 'roles_conserves', (SELECT COUNT(*)::text FROM public.roles)
  UNION ALL SELECT 3, '1. Compteurs', 'auth_users_restants', (SELECT COUNT(*)::text FROM auth.users)
  UNION ALL SELECT 4, '1. Compteurs', 'public_users_restants', (SELECT COUNT(*)::text FROM public.users)
  UNION ALL SELECT 5, '1. Compteurs', 'profiles_restants', (SELECT COUNT(*)::text FROM public.profiles)
  UNION ALL SELECT 6, '1. Compteurs', 'user_roles_restants', (SELECT COUNT(*)::text FROM public.user_roles)
),
preserved_sa AS (
  SELECT
    10 + ROW_NUMBER() OVER (ORDER BY au.created_at) AS ordre,
    '2. SUPER_ADMIN conservé' AS section,
    COALESCE(au.email, au.id::text) AS element,
    format(
      'id=%s | role=%s | status=%s | role_school=%s | profile_school=%s',
      au.id,
      r.name,
      pu.status,
      COALESCE(ur.school_id::text, 'NULL'),
      COALESCE(p.school_id::text, 'NULL')
    ) AS valeur
  FROM auth.users au
  JOIN public.users pu ON pu.id::text = au.id::text
  JOIN public.profiles p ON p.user_id::text = au.id::text AND p.deleted_at IS NULL
  JOIN public.user_roles ur ON ur.user_id::text = au.id::text
  JOIN public.roles r ON r.id::text = ur.role_id::text
  WHERE UPPER(r.name) = 'SUPER_ADMIN'
)
SELECT section, element, valeur
FROM (
  SELECT * FROM post_counts
  UNION ALL SELECT * FROM preserved_sa
) rapport
ORDER BY ordre;
