-- ============================================================================
-- Migration : Conversion sécurisée vers BOOLEAN des colonnes encore typées INTEGER
-- ----------------------------------------------------------------------------
-- Aligne PostgreSQL / PostgREST sur la sérialisation JSON booléenne d'Orion
-- (class_subjects.is_mandatory et staff.est_actif / est_prof_principal /
--  est_responsable_classe), de manière idempotente.
-- ============================================================================

DO $$
DECLARE
  v_col RECORD;
BEGIN
  FOR v_col IN
    SELECT *
    FROM (
      VALUES
        ('class_subjects', 'is_mandatory',          'true'),
        ('staff',          'est_actif',             'true'),
        ('staff',          'est_prof_principal',    'false'),
        ('staff',          'est_responsable_classe','false')
    ) AS t(tbl, col, default_bool)
  LOOP
    IF EXISTS (
      SELECT 1
      FROM information_schema.columns
      WHERE table_schema = 'public'
        AND table_name = v_col.tbl
        AND column_name = v_col.col
        AND data_type IN ('integer', 'smallint', 'bigint')
    ) THEN
      EXECUTE format('ALTER TABLE public.%I ALTER COLUMN %I DROP DEFAULT', v_col.tbl, v_col.col);
      EXECUTE format(
        'ALTER TABLE public.%I ALTER COLUMN %I TYPE boolean USING (COALESCE(%I, 0) <> 0)',
        v_col.tbl, v_col.col, v_col.col
      );
      EXECUTE format(
        'ALTER TABLE public.%I ALTER COLUMN %I SET DEFAULT %s',
        v_col.tbl, v_col.col, v_col.default_bool
      );
    END IF;
  END LOOP;
END $$;

NOTIFY pgrst, 'reload schema';
