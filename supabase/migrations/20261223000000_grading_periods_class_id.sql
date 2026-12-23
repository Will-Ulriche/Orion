-- ============================================================================
-- Migration : Ajout de class_id sur public.grading_periods
-- ----------------------------------------------------------------------------
-- Aligne le schéma Supabase sur la migration locale SQLite
-- (src-tauri/migrations/12_grading_periods_class.sql) afin que les périodes
-- configurées par classe dans « Gestion des classes » soient bien
-- synchronisées entre plusieurs PC.
--
-- Nullable pour préserver la compatibilité avec les périodes globales
-- existantes (class_id IS NULL). ON DELETE SET NULL évite de supprimer en
-- cascade l'historique des notes lors d'une suppression de classe.
-- Adapte dynamiquement le type (UUID ou TEXT) au type réel de public.classes(id).
-- ============================================================================

DO $$
DECLARE
  v_class_id_type TEXT;
BEGIN
  IF NOT EXISTS (
    SELECT 1
    FROM information_schema.columns
    WHERE table_schema = 'public'
      AND table_name = 'grading_periods'
      AND column_name = 'class_id'
  ) THEN
    SELECT CASE WHEN udt_name = 'uuid' THEN 'UUID' ELSE 'TEXT' END
      INTO v_class_id_type
    FROM information_schema.columns
    WHERE table_schema = 'public'
      AND table_name = 'classes'
      AND column_name = 'id'
    LIMIT 1;

    IF v_class_id_type IS NULL THEN
      v_class_id_type := 'TEXT';
    END IF;

    EXECUTE format(
      'ALTER TABLE public.grading_periods ADD COLUMN class_id %s REFERENCES public.classes(id) ON DELETE SET NULL',
      v_class_id_type
    );
  END IF;
END $$;

CREATE INDEX IF NOT EXISTS idx_grading_periods_class
  ON public.grading_periods(school_id, academic_year_id, class_id);

NOTIFY pgrst, 'reload schema';
