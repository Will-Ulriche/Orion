-- ============================================================================
-- PHASE 2 (SIMULATION UNIQUEMENT — LECTURE SEULE, RÉSULTAT CONSOLIDÉ)
-- Pré-contrôle & simulation de la réinitialisation pré-commercialisation
-- ----------------------------------------------------------------------------
-- Aucun DELETE / UPDATE / TRUNCATE n'est exécuté dans ce script.
-- Retourne un tableau unique complet compatible avec le SQL Editor Supabase.
-- ============================================================================

WITH schema_checks AS (
  SELECT
    1 AS ordre,
    '1. Schéma' AS section,
    'Déclencheur user_roles school_id NULL réservé SUPER_ADMIN' AS element,
    (to_regprocedure('public.enforce_user_roles_null_school_super_admin()') IS NOT NULL)::text AS valeur,
    CASE WHEN to_regprocedure('public.enforce_user_roles_null_school_super_admin()') IS NOT NULL THEN 'OK' ELSE 'MANQUANT (appliquer migration 20261201000000)' END AS statut
  UNION ALL
  SELECT
    2,
    '1. Schéma',
    'Déclencheur profiles school_id NULL réservé SUPER_ADMIN',
    (to_regprocedure('public.enforce_profiles_null_school_super_admin()') IS NOT NULL)::text,
    CASE WHEN to_regprocedure('public.enforce_profiles_null_school_super_admin()') IS NOT NULL THEN 'OK' ELSE 'MANQUANT (appliquer migration 20261201000000)' END
  UNION ALL
  SELECT
    3,
    '1. Schéma',
    'profiles.school_id nullable',
    EXISTS (
      SELECT 1 FROM information_schema.columns
      WHERE table_schema = 'public' AND table_name = 'profiles'
        AND column_name = 'school_id' AND is_nullable = 'YES'
    )::text,
    CASE WHEN EXISTS (
      SELECT 1 FROM information_schema.columns
      WHERE table_schema = 'public' AND table_name = 'profiles'
        AND column_name = 'school_id' AND is_nullable = 'YES'
    ) THEN 'OK' ELSE 'MANQUANT (appliquer migration 20261201000000)' END
  UNION ALL
  SELECT
    4,
    '1. Schéma',
    'user_roles.school_id nullable',
    EXISTS (
      SELECT 1 FROM information_schema.columns
      WHERE table_schema = 'public' AND table_name = 'user_roles'
        AND column_name = 'school_id' AND is_nullable = 'YES'
    )::text,
    CASE WHEN EXISTS (
      SELECT 1 FROM information_schema.columns
      WHERE table_schema = 'public' AND table_name = 'user_roles'
        AND column_name = 'school_id' AND is_nullable = 'YES'
    ) THEN 'OK' ELSE 'MANQUANT (appliquer migration 20261201000000)' END
),
super_admins AS (
  SELECT
    10 + ROW_NUMBER() OVER (ORDER BY au.created_at) AS ordre,
    '2. Super Admin' AS section,
    COALESCE(au.email, au.id::text) AS element,
    format(
      'status=%s | role_school=%s | profile_school=%s | deleted_at=%s | identity=%s',
      COALESCE(pu.status, 'ABSENT'),
      COALESCE(ur.school_id::text, 'NULL'),
      COALESCE(p.school_id::text, CASE WHEN p.id IS NULL THEN 'PROFIL_ABSENT' ELSE 'NULL' END),
      COALESCE(p.deleted_at::text, 'NULL'),
      EXISTS (SELECT 1 FROM auth.identities ai WHERE ai.user_id = au.id)::text
    ) AS valeur,
    CASE
      WHEN pu.status = 'ACTIVE'
        AND ur.school_id IS NULL
        AND p.id IS NOT NULL
        AND p.school_id IS NULL
        AND p.deleted_at IS NULL
        AND EXISTS (SELECT 1 FROM auth.identities ai WHERE ai.user_id = au.id)
      THEN 'CONSERVER_PRET'
      ELSE 'A_CORRIGER_AVANT_RAZ'
    END AS statut
  FROM auth.users au
  JOIN public.user_roles ur ON ur.user_id::text = au.id::text
  JOIN public.roles r ON r.id::text = ur.role_id::text
  LEFT JOIN public.users pu ON pu.id::text = au.id::text
  LEFT JOIN public.profiles p ON p.user_id::text = au.id::text
  WHERE UPPER(r.name) = 'SUPER_ADMIN'
),
auth_counts AS (
  SELECT
    100 AS ordre,
    '3. Comptes Auth' AS section,
    'auth.users à conserver (SUPER_ADMIN)' AS element,
    COUNT(*) FILTER (
      WHERE EXISTS (
        SELECT 1
        FROM public.user_roles ur
        JOIN public.roles r ON r.id::text = ur.role_id::text
        WHERE ur.user_id::text = au.id::text
          AND UPPER(r.name) = 'SUPER_ADMIN'
      )
    )::text AS valeur,
    'CONSERVER' AS statut
  FROM auth.users au
  UNION ALL
  SELECT
    101,
    '3. Comptes Auth',
    'auth.users de développement à supprimer',
    COUNT(*) FILTER (
      WHERE NOT EXISTS (
        SELECT 1
        FROM public.user_roles ur
        JOIN public.roles r ON r.id::text = ur.role_id::text
        WHERE ur.user_id::text = au.id::text
          AND UPPER(r.name) = 'SUPER_ADMIN'
      )
    )::text,
    'SUPPRIMER'
  FROM auth.users au
),
table_counts AS (
  SELECT 200 AS ordre, '4. Tables' AS section, 'public.roles (référentiel)' AS element, (SELECT COUNT(*) FROM public.roles)::text AS valeur, 'CONSERVER' AS statut
  UNION ALL SELECT 201, '4. Tables', 'public.schools', (SELECT COUNT(*) FROM public.schools)::text, 'SUPPRIMER'
  UNION ALL SELECT 202, '4. Tables', 'public.licenses', (SELECT COUNT(*) FROM public.licenses)::text, 'SUPPRIMER'
  UNION ALL SELECT 203, '4. Tables', 'public.devices', (SELECT COUNT(*) FROM public.devices)::text, 'SUPPRIMER'
  UNION ALL SELECT 204, '4. Tables', 'public.audit_logs', (SELECT COUNT(*) FROM public.audit_logs)::text, 'SUPPRIMER'
  UNION ALL SELECT 205, '4. Tables', 'public.academic_years', (SELECT COUNT(*) FROM public.academic_years)::text, 'SUPPRIMER'
  UNION ALL SELECT 206, '4. Tables', 'public.staff', (SELECT COUNT(*) FROM public.staff)::text, 'SUPPRIMER'
  UNION ALL SELECT 207, '4. Tables', 'public.students', (SELECT COUNT(*) FROM public.students)::text, 'SUPPRIMER'
  UNION ALL SELECT 208, '4. Tables', 'public.classes', (SELECT COUNT(*) FROM public.classes)::text, 'SUPPRIMER'
  UNION ALL SELECT 209, '4. Tables', 'public.enrollments', (SELECT COUNT(*) FROM public.enrollments)::text, 'SUPPRIMER'
  UNION ALL SELECT 210, '4. Tables', 'public.enrollment_history', (SELECT COUNT(*) FROM public.enrollment_history)::text, 'SUPPRIMER'
  UNION ALL SELECT 211, '4. Tables', 'public.grades', (SELECT COUNT(*) FROM public.grades)::text, 'SUPPRIMER'
  UNION ALL SELECT 212, '4. Tables', 'public.fee_structures', (SELECT COUNT(*) FROM public.fee_structures)::text, 'SUPPRIMER'
  UNION ALL SELECT 213, '4. Tables', 'public.payments', (SELECT COUNT(*) FROM public.payments)::text, 'SUPPRIMER'
  UNION ALL SELECT 214, '4. Tables', 'public.library_books', (SELECT COUNT(*) FROM public.library_books)::text, 'SUPPRIMER'
  UNION ALL SELECT 215, '4. Tables', 'public.library_loans', (SELECT COUNT(*) FROM public.library_loans)::text, 'SUPPRIMER'
),
storage_counts AS (
  SELECT
    300 + ROW_NUMBER() OVER (ORDER BY b.bucket_id) AS ordre,
    '5. Storage' AS section,
    'Bucket ' || b.bucket_id AS element,
    format(
      '%s fichier(s), %s octet(s)',
      COUNT(o.id),
      COALESCE(SUM((o.metadata->>'size')::bigint), 0)
    ) AS valeur,
    CASE WHEN COUNT(o.id) = 0 THEN 'DEJA_VIDE' ELSE 'A_VIDER_VIA_DASHBOARD' END AS statut
  FROM (VALUES ('staff-photos'), ('student-photos')) AS b(bucket_id)
  LEFT JOIN storage.objects o ON o.bucket_id = b.bucket_id
  GROUP BY b.bucket_id
)
SELECT section, element, valeur, statut
FROM (
  SELECT * FROM schema_checks
  UNION ALL SELECT * FROM super_admins
  UNION ALL SELECT * FROM auth_counts
  UNION ALL SELECT * FROM table_counts
  UNION ALL SELECT * FROM storage_counts
) rapport
ORDER BY ordre;
