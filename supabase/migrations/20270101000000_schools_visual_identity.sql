-- Migration : Colonnes d'identité visuelle & informations officielles sur public.schools
-- + Autorisation RLS UPDATE pour le rôle DIRECTION sur son propre établissement.
-- Permet la synchronisation des logos, cachet, signature et coordonnées entre tous les PC.

ALTER TABLE public.schools ADD COLUMN IF NOT EXISTS stamp_url TEXT;
ALTER TABLE public.schools ADD COLUMN IF NOT EXISTS signature_url TEXT;
ALTER TABLE public.schools ADD COLUMN IF NOT EXISTS ministry_name TEXT;
ALTER TABLE public.schools ADD COLUMN IF NOT EXISTS head_title TEXT;
ALTER TABLE public.schools ADD COLUMN IF NOT EXISTS head_name TEXT;
ALTER TABLE public.schools ADD COLUMN IF NOT EXISTS slogan TEXT;
ALTER TABLE public.schools ADD COLUMN IF NOT EXISTS registration_number TEXT;

-- Autoriser la DIRECTION d'un établissement à mettre à jour la fiche de son
-- propre établissement (la création et la suppression restent réservées au SUPER_ADMIN).
DROP POLICY IF EXISTS schools_direction_update ON public.schools;
CREATE POLICY schools_direction_update ON public.schools
  FOR UPDATE
  TO authenticated
  USING (public.can_manage_school(id::text, ARRAY['DIRECTION']::text[]))
  WITH CHECK (public.can_manage_school(id::text, ARRAY['DIRECTION']::text[]));
