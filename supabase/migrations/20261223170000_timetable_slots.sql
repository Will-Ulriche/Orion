-- ============================================================================
-- Migration : Création et sécurisation de public.timetable_slots
-- ----------------------------------------------------------------------------
-- Aligne le schéma Supabase sur la migration locale SQLite
-- (src-tauri/migrations/16_timetable.sql) afin que les emplois du temps
-- configurés dans Orion soient synchronisés entre tous les PC.
--
-- Les types (UUID ou TEXT) sont détectés dynamiquement sur les tables parentes
-- réelles de l'instance cible (compatible schéma UUID pur et schéma TEXT live).
-- ============================================================================

DO $$
DECLARE
  v_id_type TEXT;
  v_school_id_type TEXT;
  v_year_id_type TEXT;
  v_class_id_type TEXT;
  v_subject_id_type TEXT;
BEGIN
  IF to_regclass('public.timetable_slots') IS NULL THEN
    SELECT CASE WHEN udt_name = 'uuid' THEN 'UUID' ELSE 'TEXT' END
      INTO v_school_id_type
    FROM information_schema.columns
    WHERE table_schema = 'public' AND table_name = 'schools' AND column_name = 'id'
    LIMIT 1;
    v_school_id_type := COALESCE(v_school_id_type, 'TEXT');

    SELECT CASE WHEN udt_name = 'uuid' THEN 'UUID' ELSE 'TEXT' END
      INTO v_year_id_type
    FROM information_schema.columns
    WHERE table_schema = 'public' AND table_name = 'academic_years' AND column_name = 'id'
    LIMIT 1;
    v_year_id_type := COALESCE(v_year_id_type, 'TEXT');

    SELECT CASE WHEN udt_name = 'uuid' THEN 'UUID' ELSE 'TEXT' END
      INTO v_class_id_type
    FROM information_schema.columns
    WHERE table_schema = 'public' AND table_name = 'classes' AND column_name = 'id'
    LIMIT 1;
    v_class_id_type := COALESCE(v_class_id_type, 'TEXT');

    SELECT CASE WHEN udt_name = 'uuid' THEN 'UUID' ELSE 'TEXT' END
      INTO v_subject_id_type
    FROM information_schema.columns
    WHERE table_schema = 'public' AND table_name = 'subjects' AND column_name = 'id'
    LIMIT 1;
    v_subject_id_type := COALESCE(v_subject_id_type, 'TEXT');

    v_id_type := CASE WHEN v_class_id_type = 'UUID' THEN 'UUID' ELSE 'TEXT' END;

    EXECUTE format(
      'CREATE TABLE public.timetable_slots (
        id %s PRIMARY KEY,
        school_id %s NOT NULL REFERENCES public.schools(id) ON DELETE CASCADE,
        academic_year_id %s NOT NULL REFERENCES public.academic_years(id) ON DELETE CASCADE,
        class_id %s NOT NULL REFERENCES public.classes(id) ON DELETE CASCADE,
        day_of_week INTEGER NOT NULL,
        slot_index INTEGER NOT NULL,
        subject_id %s REFERENCES public.subjects(id) ON DELETE SET NULL,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        UNIQUE (academic_year_id, class_id, day_of_week, slot_index)
      )',
      v_id_type, v_school_id_type, v_year_id_type, v_class_id_type, v_subject_id_type
    );
  END IF;
END $$;

CREATE INDEX IF NOT EXISTS idx_timetable_class
  ON public.timetable_slots(school_id, academic_year_id, class_id);

-- Privilèges & RLS alignés sur 20261121130000_rbac_scope_no_implicit_super_admin.sql
REVOKE ALL ON TABLE public.timetable_slots FROM anon;
GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE public.timetable_slots TO authenticated;

ALTER TABLE public.timetable_slots ENABLE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS timetable_slots_select ON public.timetable_slots;
DROP POLICY IF EXISTS timetable_slots_insert ON public.timetable_slots;
DROP POLICY IF EXISTS timetable_slots_update ON public.timetable_slots;
DROP POLICY IF EXISTS timetable_slots_delete ON public.timetable_slots;

CREATE POLICY timetable_slots_select ON public.timetable_slots
  FOR SELECT TO authenticated
  USING (school_id::text IN (SELECT public.user_school_ids()));

CREATE POLICY timetable_slots_insert ON public.timetable_slots
  FOR INSERT TO authenticated
  WITH CHECK (public.can_manage_school(school_id::text, ARRAY['DIRECTION','SECRETAIRE']::text[]));

CREATE POLICY timetable_slots_update ON public.timetable_slots
  FOR UPDATE TO authenticated
  USING (public.can_manage_school(school_id::text, ARRAY['DIRECTION','SECRETAIRE']::text[]))
  WITH CHECK (public.can_manage_school(school_id::text, ARRAY['DIRECTION','SECRETAIRE']::text[]));

CREATE POLICY timetable_slots_delete ON public.timetable_slots
  FOR DELETE TO authenticated
  USING (public.can_manage_school(school_id::text, ARRAY['DIRECTION','SECRETAIRE']::text[]));

-- Trigger updated_at pour la synchronisation incrémentale
DROP TRIGGER IF EXISTS trg_timetable_slots_updated_at ON public.timetable_slots;
CREATE TRIGGER trg_timetable_slots_updated_at
  BEFORE UPDATE ON public.timetable_slots
  FOR EACH ROW EXECUTE FUNCTION public.set_updated_at();

NOTIFY pgrst, 'reload schema';
