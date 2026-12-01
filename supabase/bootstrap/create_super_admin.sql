-- ============================================================
-- BOOTSTRAP — Création / réparation idempotente d'un SUPER_ADMIN global
-- ------------------------------------------------------------
-- À exécuter dans le SQL Editor Supabase, APRÈS avoir appliqué
-- la migration 20261201000000_detach_super_admin_from_school.sql.
--
-- Caractéristiques :
--  - Aucun rattachement à un établissement (school_id = NULL)
--  - Aucune suppression destructive de auth.users (réutilise l'UUID existant)
--
-- ⚠️  Changez l'email et le mot de passe ci-dessous avant d'exécuter.
-- ============================================================

DO $$
DECLARE
  v_email     text := 'admin@orion.app';      -- ← à changer si souhaité
  v_password  text := 'ChangeMoi!2026';       -- ← à changer (min. 6 caractères)
  v_first     text := 'Super';
  v_last      text := 'Admin';
  v_user_id   uuid;
  v_role_id   text;
BEGIN
  -- 1) Rôle SUPER_ADMIN (créé par la migration init).
  SELECT id INTO v_role_id FROM public.roles WHERE UPPER(name) = 'SUPER_ADMIN' LIMIT 1;
  IF v_role_id IS NULL THEN
    INSERT INTO public.roles (id, name, description)
    VALUES ('role_admin', 'SUPER_ADMIN', 'Administrateur système')
    RETURNING id INTO v_role_id;
  END IF;

  -- 2) Utilisateur d'authentification (auth.users) : réutiliser sans supprimer s'il existe déjà.
  SELECT id INTO v_user_id
  FROM auth.users
  WHERE LOWER(email) = LOWER(v_email)
  LIMIT 1;

  IF v_user_id IS NULL THEN
    v_user_id := gen_random_uuid();
    INSERT INTO auth.users (
      instance_id, id, aud, role, email, encrypted_password,
      email_confirmed_at, created_at, updated_at,
      raw_app_meta_data, raw_user_meta_data,
      confirmation_token, recovery_token, email_change_token_new, email_change
    ) VALUES (
      '00000000-0000-0000-0000-000000000000',
      v_user_id, 'authenticated', 'authenticated',
      v_email, crypt(v_password, gen_salt('bf')),
      now(), now(), now(),
      '{"provider":"email","providers":["email"]}'::jsonb,
      '{}'::jsonb,
      '', '', '', ''
    );
  ELSE
    UPDATE auth.users
    SET encrypted_password = crypt(v_password, gen_salt('bf')),
        email_confirmed_at = COALESCE(email_confirmed_at, now()),
        updated_at = now(),
        raw_app_meta_data = COALESCE(raw_app_meta_data, '{}'::jsonb)
          || '{"provider":"email","providers":["email"]}'::jsonb
    WHERE id = v_user_id;
  END IF;

  -- 3) Identité email (requise pour signInWithPassword) si absente.
  IF NOT EXISTS (
    SELECT 1 FROM auth.identities
    WHERE user_id = v_user_id AND provider = 'email'
  ) THEN
    INSERT INTO auth.identities (
      id, user_id, provider_id, identity_data, provider,
      last_sign_in_at, created_at, updated_at
    ) VALUES (
      gen_random_uuid(), v_user_id, v_user_id::text,
      jsonb_build_object('sub', v_user_id::text, 'email', v_email),
      'email', now(), now(), now()
    );
  END IF;

  -- 4) Reflet dans public.users (toujours ACTIVE).
  INSERT INTO public.users (id, email, status)
  VALUES (v_user_id, v_email, 'ACTIVE')
  ON CONFLICT (id) DO UPDATE
    SET email = EXCLUDED.email,
        status = 'ACTIVE',
        updated_at = now();

  -- 5) Profil global (school_id = NULL, sans création d'école fictive).
  IF EXISTS (
    SELECT 1 FROM public.profiles
    WHERE user_id::text = v_user_id::text
      AND school_id IS NULL
      AND deleted_at IS NULL
  ) THEN
    UPDATE public.profiles
    SET first_name = COALESCE(NULLIF(TRIM(first_name), ''), v_first),
        last_name  = COALESCE(NULLIF(TRIM(last_name), ''), v_last),
        updated_at = now()
    WHERE user_id::text = v_user_id::text
      AND school_id IS NULL
      AND deleted_at IS NULL;
  ELSIF EXISTS (
    SELECT 1 FROM public.profiles
    WHERE user_id::text = v_user_id::text
      AND deleted_at IS NULL
  ) THEN
    UPDATE public.profiles
    SET school_id = NULL,
        first_name = COALESCE(NULLIF(TRIM(first_name), ''), v_first),
        last_name  = COALESCE(NULLIF(TRIM(last_name), ''), v_last),
        updated_at = now()
    WHERE id::text = (
      SELECT p.id::text
      FROM public.profiles p
      WHERE p.user_id::text = v_user_id::text
        AND p.deleted_at IS NULL
      ORDER BY p.created_at ASC NULLS LAST, p.id::text ASC
      LIMIT 1
    );
  ELSE
    INSERT INTO public.profiles (id, user_id, school_id, first_name, last_name)
    VALUES (gen_random_uuid()::text, v_user_id, NULL, v_first, v_last);
  END IF;

  -- 6) Attribution globale du rôle SUPER_ADMIN (school_id = NULL).
  IF NOT EXISTS (
    SELECT 1 FROM public.user_roles
    WHERE user_id::text = v_user_id::text
      AND role_id::text = v_role_id
      AND school_id IS NULL
  ) THEN
    INSERT INTO public.user_roles (id, user_id, school_id, role_id)
    VALUES (gen_random_uuid()::text, v_user_id, NULL, v_role_id);
  END IF;

  RAISE NOTICE 'Super-admin global prêt : % (id = %, school_id = NULL)', v_email, v_user_id;
END $$;

-- Vérification
SELECT u.email, ur.school_id, r.name AS role
FROM public.users u
JOIN public.user_roles ur ON ur.user_id = u.id::text
JOIN public.roles r ON r.id = ur.role_id
WHERE UPPER(r.name) = 'SUPER_ADMIN';
