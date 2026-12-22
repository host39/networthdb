import type { UserRole } from "@rsauth/contracts";

export const ROLES = ["administrator", "manager", "user"] as const satisfies readonly UserRole[];

export function roleName(role: string): string {
  return role.charAt(0).toUpperCase() + role.slice(1);
}
