-- ============================================================
-- Migration : Autoriser les membres rattachés (Secrétaire, Professeur,
-- Comptable) à obtenir un jeton de licence sur un appareil DÉJÀ activé
-- sur la licence courante, tout en réservant l'activation d'un NOUVEL
-- appareil exclusivement à la DIRECTION (ou SUPER_ADMIN).
-- ============================================================

CREATE OR REPLACE FUNCTION public.register_or_reactivate_device(
  p_license_id text,
  p_device_identifier text,
  p_device_name text DEFAULT NULL,
  p_platform text DEFAULT NULL
)
RETURNS jsonb
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
  v_user_id text := auth.uid()::text;
  v_clean_identifier text := btrim(p_device_identifier);
  v_lic public.licenses%ROWTYPE;
  v_dev public.devices%ROWTYPE;
  v_user_schools text[];
  v_count integer;
  v_max integer;
  v_device_id text;
  v_is_super_admin boolean := public.is_super_admin();
  v_already_active_on_license boolean := false;
BEGIN
  IF v_user_id IS NULL THEN
    RAISE EXCEPTION 'Authentification requise pour enregistrer un appareil'
      USING ERRCODE = '42501';
  END IF;

  IF v_clean_identifier IS NULL OR v_clean_identifier = '' OR length(v_clean_identifier) > 512 THEN
    RAISE EXCEPTION 'Identifiant d''appareil invalide'
      USING ERRCODE = '22023';
  END IF;

  SELECT * INTO v_lic
    FROM public.licenses
   WHERE id::text = p_license_id::text
   FOR UPDATE;

  IF NOT FOUND THEN
    RAISE EXCEPTION 'Licence introuvable'
      USING ERRCODE = 'P0002';
  END IF;

  IF NOT v_is_super_admin THEN
    SELECT array_agg(school_id::text) INTO v_user_schools
      FROM public.user_school_ids() AS school_id;

    IF v_user_schools IS NULL OR NOT (v_lic.school_id::text = ANY(v_user_schools)) THEN
      RAISE EXCEPTION 'Non autorisé pour cet établissement'
        USING ERRCODE = '42501';
    END IF;
  END IF;

  IF NOT v_lic.is_current THEN
    RAISE EXCEPTION 'Licence remplacée ou archivée'
      USING ERRCODE = 'P0001';
  END IF;

  IF v_lic.status <> 'ACTIVE' THEN
    RAISE EXCEPTION 'Licence non active'
      USING ERRCODE = 'P0001';
  END IF;

  IF v_lic.starts_at IS NOT NULL AND v_lic.starts_at > now() THEN
    RAISE EXCEPTION 'Licence pas encore active'
      USING ERRCODE = 'P0001';
  END IF;

  IF v_lic.expires_at IS NOT NULL AND v_lic.expires_at <= now() THEN
    RAISE EXCEPTION 'Licence expirée'
      USING ERRCODE = 'P0001';
  END IF;

  v_max := coalesce(v_lic.max_devices, 1);
  IF v_max < 1 THEN
    RAISE EXCEPTION 'Quota d''appareils invalide'
      USING ERRCODE = '22023';
  END IF;

  SELECT * INTO v_dev
    FROM public.devices
   WHERE device_identifier = v_clean_identifier
   FOR UPDATE;

  v_already_active_on_license := FOUND
    AND v_dev.deleted_at IS NULL
    AND v_dev.status = 'ACTIVE'
    AND v_dev.license_id::text = v_lic.id::text
    AND v_dev.school_id::text = v_lic.school_id::text;

  -- Seule la DIRECTION (ou SUPER_ADMIN) peut activer un nouvel appareil,
  -- réactiver un poste révoqué ou transférer un poste vers une nouvelle licence.
  IF NOT v_already_active_on_license
     AND NOT v_is_super_admin
     AND NOT public.has_school_role(v_lic.school_id::text, ARRAY['DIRECTION']::text[]) THEN
    RAISE EXCEPTION 'Seule la direction de l''établissement peut enregistrer un nouvel appareil'
      USING ERRCODE = '42501';
  END IF;

  IF FOUND THEN
    IF v_dev.deleted_at IS NULL AND v_dev.status = 'ACTIVE'
       AND (v_dev.license_id::text IS DISTINCT FROM v_lic.id::text
            OR v_dev.school_id::text IS DISTINCT FROM v_lic.school_id::text) THEN
      IF NOT (
        v_dev.school_id::text = v_lic.school_id::text
        AND EXISTS (
          SELECT 1
            FROM public.licenses l
           WHERE l.id::text = v_dev.license_id::text
             AND l.school_id::text = v_lic.school_id::text
             AND l.is_current = false
        )
      ) THEN
        RAISE EXCEPTION 'Appareil déjà associé à une autre licence'
          USING ERRCODE = '42501';
      END IF;

      SELECT count(*) INTO v_count
        FROM public.devices
       WHERE license_id::text = v_lic.id::text
         AND deleted_at IS NULL
         AND status = 'ACTIVE';

      IF v_count >= v_max THEN
        RAISE EXCEPTION 'Limite d''appareils atteinte pour cette licence'
          USING ERRCODE = 'P0001', DETAIL = 'DEVICE_LIMIT_REACHED';
      END IF;
    ELSIF v_dev.deleted_at IS NOT NULL OR v_dev.status <> 'ACTIVE' THEN
      SELECT count(*) INTO v_count
        FROM public.devices
       WHERE license_id::text = v_lic.id::text
         AND deleted_at IS NULL
         AND status = 'ACTIVE';

      IF v_count >= v_max THEN
        RAISE EXCEPTION 'Limite d''appareils atteinte pour cette licence'
          USING ERRCODE = 'P0001', DETAIL = 'DEVICE_LIMIT_REACHED';
      END IF;
    END IF;

    UPDATE public.devices
       SET school_id = v_lic.school_id,
           license_id = v_lic.id,
           device_name = coalesce(nullif(btrim(p_device_name), ''), device_name),
           platform = coalesce(nullif(btrim(p_platform), ''), platform),
           status = 'ACTIVE',
           deleted_at = NULL,
           last_seen_at = now(),
           updated_at = now()
     WHERE id::text = v_dev.id::text
     RETURNING id::text INTO v_device_id;
  ELSE
    SELECT count(*) INTO v_count
      FROM public.devices
     WHERE license_id::text = v_lic.id::text
       AND deleted_at IS NULL
       AND status = 'ACTIVE';

    IF v_count >= v_max THEN
      RAISE EXCEPTION 'Limite d''appareils atteinte pour cette licence'
        USING ERRCODE = 'P0001', DETAIL = 'DEVICE_LIMIT_REACHED';
    END IF;

    INSERT INTO public.devices (
      school_id, license_id, device_identifier, device_name, platform,
      status, last_seen_at
    ) VALUES (
      v_lic.school_id, v_lic.id, v_clean_identifier,
      nullif(btrim(p_device_name), ''), nullif(btrim(p_platform), ''),
      'ACTIVE', now()
    )
    RETURNING id::text INTO v_device_id;
  END IF;

  RETURN jsonb_build_object(
    'device_id', v_device_id,
    'device_identifier', v_clean_identifier,
    'license_id', v_lic.id::text,
    'school_id', v_lic.school_id::text,
    'max_devices', v_max
  );
END;
$$;

REVOKE ALL ON FUNCTION public.register_or_reactivate_device(text, text, text, text) FROM PUBLIC, anon;
GRANT EXECUTE ON FUNCTION public.register_or_reactivate_device(text, text, text, text) TO authenticated, service_role;

NOTIFY pgrst, 'reload schema';
