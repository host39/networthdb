import { randomUUID } from "node:crypto";
import { createPasswordHasher } from "@ndb/auth";
import { Password, Username } from "@ndb/core";
import { dbPoolConfig } from "@ndb/database/config";
import { parseDbEnv } from "@ndb/database/env";
import { Pool } from "pg";

const username = process.env.BOOTSTRAP_ADMIN_USERNAME?.trim();
const password = process.env.BOOTSTRAP_ADMIN_PASSWORD;

if (!username || !password) {
  console.log("deploy.bootstrap.admin.skipped.no-env");
  process.exit(0);
}

const pool = new Pool(dbPoolConfig(parseDbEnv()));

try {
  const countResult = await pool.query<{ count: string }>(
    "SELECT COUNT(*)::int AS count FROM users"
  );
  const count = Number(countResult.rows[0]?.count ?? 0);

  if (count > 0) {
    console.log("deploy.bootstrap.admin.skipped.users-exist");
    process.exit(0);
  }

  // The first administrator gets the same password rules as everyone else.
  const passwordHash = await createPasswordHasher().hash(
    Password.parse(password, "production").toString()
  );
  const id = randomUUID();
  const createdAt = new Date();

  await pool.query(
    `INSERT INTO users (
      id,
      username,
      password_hash,
      role,
      created_at,
      multifactor_enabled,
      multifactor_failed_count
    ) VALUES ($1, $2, $3, 'administrator', $4, false, 0)`,
    // Stored the way sign-in looks it up, or a mixed-case value could never log in.
    [id, Username.parse(username).toString(), passwordHash, createdAt]
  );

  console.log("deploy.bootstrap.admin.created", { username });
} finally {
  await pool.end();
}
