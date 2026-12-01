-- ============================================================================
-- Détachement propre et sécurisé du compte SUPER_ADMIN de toute école
-- ============================================================================
-- 1. Autorise profiles.school_id = NULL et user_roles.school_id = NULL.
-- 2. Restreint STRICTEMENT school_id IS NULL au rôle SUPER_ADMIN via des
--    déclencheurs serveur (aucun autre rôle ne peut exister sans école).
-- 3. Détache les attributions et profils SUPER_ADMIN existants de toute école
--    fictive (ex: ORION-ADMIN) ou école où ils n'ont aucun autre rôle métier.
-- 4. Préserve intégralement is_super_admin(), user_school_ids() et toutes
--    les politiques RLS existantes.
-- ============================================================================

-- 1. Rendre school_id optionnel sur profiles et user_roles
ALTER TABLE public.profiles
  ALTER COLUMN school_id DROP NOT NULL;

ALTER TABLE public.user_roles
  ALTER COLUMN school_id DROP NOT NULL;

-- 2. Migration sécurisée des données existantes
DO $$
DECLARE
  v_sa_role_id TEXT;
BEGIN
  SELECT id::text INTO v_sa_role_id
  FROM public.roles
  WHERE UPPER(name) = 'SUPER_ADMIN'
  LIMIT 1;

  IF v_sa_role_id IS NOT NULL THEN
    -- Supprimer d'éventuels doublons d'attribution SUPER_ADMIN pour un même user_id
    -- (on conserve en priorité une ligne déjà à school_id IS NULL, sinon la plus ancienne)
    DELETE FROM public.user_roles ur
    WHERE ur.role_id::text = v_sa_role_id
      AND ur.id::text <> (
        SELECT ur2.id::text
        FROM public.user_roles ur2
        WHERE ur2.user_id::text = ur.user_id::text
          AND ur2.role_id::text = v_sa_role_id
        ORDER BY (ur2.school_id IS NULL) DESC, ur2.created_at ASC NULLS LAST, ur2.id::text ASC
        LIMIT 1
      );

    -- Détacher le rôle SUPER_ADMIN de toute école
    UPDATE public.user_roles
    SET school_id = NULL
    WHERE role_id::text = v_sa_role_id
      AND school_id IS NOT NULL;

    -- Détacher les profils des utilisateurs SUPER_ADMIN lorsque le profil est lié à ORION-ADMIN
    -- ou à un établissement où cet utilisateur ne possède aucun autre rôle métier
    UPDATE public.profiles p
    SET school_id = NULL,
        updated_at = NOW()
    WHERE p.school_id IS NOT NULL
      AND EXISTS (
        SELECT 1
        FROM public.user_roles ur
        WHERE ur.user_id::text = p.user_id::text
          AND ur.role_id::text = v_sa_role_id
      )
      AND (
        EXISTS (
          SELECT 1
          FROM public.schools s
          WHERE s.id::text = p.school_id::text
            AND UPPER(COALESCE(s.short_name, '')) = 'ORION-ADMIN'
        )
        OR NOT EXISTS (
          SELECT 1
          FROM public.user_roles ur_other
          WHERE ur_other.user_id::text = p.user_id::text
            AND ur_other.school_id::text = p.school_id::text
            AND ur_other.role_id::text <> v_sa_role_id
        )
      );

    -- En cas de profils actifs multiples devenus globaux pour le même user_id,
    -- conserver uniquement le plus récent/complet et soft-delete les doublons
    UPDATE public.profiles p
    SET deleted_at = NOW(),
        updated_at = NOW()
    WHERE p.school_id IS NULL
      AND p.deleted_at IS NULL
      AND p.id::text <> (
        SELECT p2.id::text
        FROM public.profiles p2
        WHERE p2.user_id::text = p.user_id::text
          AND p2.school_id IS NULL
          AND p2.deleted_at IS NULL
        ORDER BY p2.created_at ASC NULLS LAST, p2.id::text ASC
        LIMIT 1
      );
  END IF;
END $$;

-- 3. Index uniques partiels pour les entités globales SUPER_ADMIN
CREATE UNIQUE INDEX IF NOT EXISTS idx_user_roles_global_super_admin_uidx
  ON public.user_roles (user_id, role_id)
  WHERE school_id IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS idx_profiles_global_user_uidx
  ON public.profiles (user_id)
  WHERE school_id IS NULL AND deleted_at IS NULL;

-- 4. Verrous d'intégrité stricts : school_id IS NULL strictement réservé à SUPER_ADMIN
CREATE OR REPLACE FUNCTION public.enforce_user_roles_null_school_super_admin()
RETURNS TRIGGER
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
  IF NEW.school_id IS NULL THEN
    IF NOT EXISTS (
      SELECT 1
      FROM public.roles r
      WHERE r.id::text = NEW.role_id::text
        AND UPPER(r.name) = 'SUPER_ADMIN'
    ) THEN
      RAISE EXCEPTION 'Violation de sécurité : user_roles.school_id IS NULL est strictement réservé au rôle SUPER_ADMIN';
    END IF;
  END IF;
  RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS trg_user_roles_null_school_super_admin ON public.user_roles;
CREATE TRIGGER trg_user_roles_null_school_super_admin
  BEFORE INSERT OR UPDATE ON public.user_roles
  FOR EACH ROW
  EXECUTE FUNCTION public.enforce_user_roles_null_school_super_admin();

CREATE OR REPLACE FUNCTION public.enforce_profiles_null_school_super_admin()
RETURNS TRIGGER
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
  IF TG_TABLE_NAME = 'profiles' THEN
    IF NEW.school_id IS NULL AND EXISTS (
      SELECT 1
      FROM public.profiles p
      WHERE p.id::text = NEW.id::text
        AND p.school_id IS NULL
        AND p.deleted_at IS NULL
    ) THEN
      IF NOT EXISTS (
        SELECT 1
        FROM public.user_roles ur
        JOIN public.roles r ON r.id::text = ur.role_id::text
        WHERE ur.user_id::text = NEW.user_id::text
          AND UPPER(r.name) = 'SUPER_ADMIN'
      ) THEN
        RAISE EXCEPTION 'Violation de sécurité : profiles.school_id IS NULL est strictement réservé aux comptes SUPER_ADMIN actifs';
      END IF;
    END IF;
    RETURN NULL;
  END IF;

  IF EXISTS (
    SELECT 1
    FROM public.profiles p
    WHERE p.user_id::text = OLD.user_id::text
      AND p.school_id IS NULL
      AND p.deleted_at IS NULL
  ) AND NOT EXISTS (
    SELECT 1
    FROM public.user_roles ur
    JOIN public.roles r ON r.id::text = ur.role_id::text
    WHERE ur.user_id::text = OLD.user_id::text
      AND UPPER(r.name) = 'SUPER_ADMIN'
  ) THEN
    RAISE EXCEPTION 'Violation de sécurité : impossible de retirer SUPER_ADMIN tant qu''un profil global actif (school_id IS NULL) subsiste';
  END IF;

  RETURN NULL;
END;
$$;

DROP TRIGGER IF EXISTS trg_profiles_null_school_super_admin ON public.profiles;
CREATE CONSTRAINT TRIGGER trg_profiles_null_school_super_admin
  AFTER INSERT OR UPDATE ON public.profiles
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW
  EXECUTE FUNCTION public.enforce_profiles_null_school_super_admin();

DROP TRIGGER IF EXISTS trg_user_roles_keep_super_admin_for_null_profile ON public.user_roles;
CREATE CONSTRAINT TRIGGER trg_user_roles_keep_super_admin_for_null_profile
  AFTER UPDATE OR DELETE ON public.user_roles
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW
  EXECUTE FUNCTION public.enforce_profiles_null_school_super_admin();
