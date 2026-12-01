-- ============================================================
-- Migration 32 : Détachement du SUPER_ADMIN de toute école
-- ============================================================
-- 1. Rend profiles.school_id et user_roles.school_id nullable.
-- 2. Restreint school_id IS NULL au rôle SUPER_ADMIN ('role_admin').
-- 3. Migre vers school_id = NULL les attributions SUPER_ADMIN et les
--    profils exclusivement SUPER_ADMIN sans casser les rôles scolaires.
-- ============================================================

-- 1. Reconstruction de user_roles avec school_id nullable et garde CHECK
CREATE TABLE user_roles_new (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    school_id TEXT,
    role_id TEXT NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    CHECK (school_id IS NOT NULL OR role_id = 'role_admin'),
    FOREIGN KEY (user_id) REFERENCES users(id),
    FOREIGN KEY (school_id) REFERENCES schools(id),
    FOREIGN KEY (role_id) REFERENCES roles(id)
);

INSERT INTO user_roles_new (id, user_id, school_id, role_id, created_at)
SELECT
    MIN(ur.id),
    ur.user_id,
    CASE WHEN UPPER(r.name) = 'SUPER_ADMIN' THEN NULL ELSE ur.school_id END,
    ur.role_id,
    MIN(ur.created_at)
FROM user_roles ur
JOIN roles r ON r.id = ur.role_id
GROUP BY
    ur.user_id,
    CASE WHEN UPPER(r.name) = 'SUPER_ADMIN' THEN NULL ELSE ur.school_id END,
    ur.role_id;

DROP TABLE user_roles;
ALTER TABLE user_roles_new RENAME TO user_roles;

CREATE UNIQUE INDEX IF NOT EXISTS idx_user_roles_global_super_admin
    ON user_roles(user_id, role_id)
    WHERE school_id IS NULL;

-- 2. Reconstruction de profiles avec school_id nullable (en conservant staff_id)
CREATE TABLE profiles_new (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    school_id TEXT,
    first_name TEXT NOT NULL,
    last_name TEXT NOT NULL,
    phone TEXT,
    staff_id TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    deleted_at DATETIME,
    FOREIGN KEY (user_id) REFERENCES users(id),
    FOREIGN KEY (school_id) REFERENCES schools(id)
);

INSERT INTO profiles_new (
    id, user_id, school_id, first_name, last_name,
    phone, staff_id, created_at, updated_at, deleted_at
)
SELECT
    p.id,
    p.user_id,
    CASE
        WHEN EXISTS (
            SELECT 1
            FROM user_roles ur
            JOIN roles r ON r.id = ur.role_id
            WHERE ur.user_id = p.user_id AND UPPER(r.name) = 'SUPER_ADMIN'
        )
        AND NOT EXISTS (
            SELECT 1
            FROM user_roles ur2
            JOIN roles r2 ON r2.id = ur2.role_id
            WHERE ur2.user_id = p.user_id
              AND ur2.school_id = p.school_id
              AND UPPER(r2.name) <> 'SUPER_ADMIN'
        )
        THEN NULL
        ELSE p.school_id
    END,
    p.first_name,
    p.last_name,
    p.phone,
    p.staff_id,
    p.created_at,
    p.updated_at,
    p.deleted_at
FROM profiles p;

-- Dédupliquer d'éventuels profils globaux multiples devenus school_id IS NULL
UPDATE profiles_new
SET deleted_at = CURRENT_TIMESTAMP
WHERE school_id IS NULL
  AND deleted_at IS NULL
  AND id <> (
      SELECT p2.id
      FROM profiles_new p2
      WHERE p2.user_id = profiles_new.user_id
        AND p2.school_id IS NULL
        AND p2.deleted_at IS NULL
      ORDER BY p2.created_at ASC, p2.id ASC
      LIMIT 1
  );

DROP TABLE profiles;
ALTER TABLE profiles_new RENAME TO profiles;

CREATE INDEX IF NOT EXISTS idx_profiles_staff ON profiles(staff_id);
CREATE INDEX IF NOT EXISTS idx_profiles_user_school ON profiles(user_id, school_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_profiles_global_user
    ON profiles(user_id)
    WHERE school_id IS NULL AND deleted_at IS NULL;
