import type { User, Username } from "@core/domains/user/entities/user/index";
import type { Role } from "@core/domains/user/helpers";
import type { Pagination, Sort } from "@core/shared/query";

export type UserFilters = {
  id?: string;
  username?: Username;
  role?: Role;
  multifactorEnabled?: boolean;
  search?: string;
};

export type UserSortColumn = "username" | "createdAt";

type ClientSettingsRecord = Record<string, unknown> | null;

export interface UserRepository {
  create(user: User): Promise<User>;
  findById(id: string): Promise<User | null>;
  findByFilters(
    filters: UserFilters,
    sort?: Sort<UserSortColumn>,
    pagination?: Pagination
  ): Promise<User[]>;
  save(user: User): Promise<User>;
  /** Records a TOTP step as spent. False when that step, or a later one, was already used. */
  claimTotpStep(userId: string, step: number): Promise<boolean>;
  /**
   * Counts one failed multifactor attempt and locks the account at `maxFailures`, in a single
   * statement so that concurrent attempts cannot each read the same count.
   */
  recordMfaFailure(userId: string, maxFailures: number, lockedUntil: Date): Promise<void>;
  /** Resets the failure count after a success. False when the account is locked right now. */
  clearMfaFailures(userId: string): Promise<boolean>;
  aggregate(filters: UserFilters): Promise<number>;
  delete(filters: UserFilters): Promise<void>;
  getClientSettings(userId: string): Promise<ClientSettingsRecord>;
  saveClientSettings(userId: string, value: ClientSettingsRecord): Promise<ClientSettingsRecord>;
}
