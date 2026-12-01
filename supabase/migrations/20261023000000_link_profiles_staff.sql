-- ============================================================
-- Migration : lien entre les profils utilisateurs et le personnel
-- ============================================================
-- Adapte dynamiquement le type de `profiles.staff_id` (UUID ou TEXT)
-- au type réel de `public.staff(id)` sur l'instance cible.
DO $$
DECLARE
  v_staff_id_type TEXT;
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_schema = 'public' AND table_name = 'profiles' AND column_name = 'staff_id'
  ) THEN
    SELECT CASE WHEN udt_name = 'uuid' THEN 'UUID' ELSE 'TEXT' END
      INTO v_staff_id_type
    FROM information_schema.columns
    WHERE table_schema = 'public' AND table_name = 'staff' AND column_name = 'id'
    LIMIT 1;

    IF v_staff_id_type IS NULL THEN
      v_staff_id_type := 'TEXT';
    END IF;

    EXECUTE format(
      'ALTER TABLE public.profiles ADD COLUMN staff_id %s REFERENCES public.staff(id) ON DELETE SET NULL',
      v_staff_id_type
    );
  END IF;
END $$;

CREATE INDEX IF NOT EXISTS idx_profiles_staff ON public.profiles(staff_id);
NOTIFY pgrst, 'reload schema';
