import type { User } from "@core/domains/user/entities/user/index";
import type {
  UserFilters,
  UserRepository,
  UserSortColumn,
} from "@core/domains/user/repositories/user-repository";
import { ConflictError } from "@core/shared/errors/domain-error";
import type { Pagination, Sort } from "@core/shared/query";
import { paginate, sortByColumn } from "@core/tests/fakes/repository-helpers";

export class InMemoryUserRepository implements UserRepository {
  private readonly byUsername = new Map<string, User>();
  private readonly clientSettingsByUserId = new Map<string, Record<string, unknown> | null>();

  async create(user: User): Promise<User> {
    const key = user.username.toString();
    if (this.byUsername.has(key)) {
      throw new ConflictError("Username is already taken.", { username: key });
    }

    this.byUsername.set(key, user);
    return user;
  }

  async findById(id: string): Promise<User | null> {
    for (const user of this.byUsername.values()) {
      if (user.id === id) {
        return user;
      }
    }

    return null;
  }

  async findByFilters(
    filters: UserFilters,
    sort?: Sort<UserSortColumn>,
    pagination?: Pagination
  ): Promise<User[]> {
    let items = [...this.byUsername.values()].filter((user) => this.matches(user, filters));
    items = sortByColumn(
      items,
      {
        username: (user) => user.username.toString(),
        createdAt: (user) => user.createdAt,
      },
      sort
    );
    return paginate(items, pagination);
  }

  async save(user: User): Promise<User> {
    for (const [key, existing] of this.byUsername.entries()) {
      if (existing.id === user.id && key !== user.username.toString()) {
        this.byUsername.delete(key);
      }
    }

    const key = user.username.toString();
    const existing = this.byUsername.get(key);
    if (existing && existing.id !== user.id) {
      throw new ConflictError("Username is already taken.", { username: key });
    }

    this.byUsername.set(key, user);
    return user;
  }

  async aggregate(filters: UserFilters): Promise<number> {
    return [...this.byUsername.values()].filter((user) => this.matches(user, filters)).length;
  }

  async delete(filters: UserFilters): Promise<void> {
    for (const [key, user] of this.byUsername.entries()) {
      if (this.matches(user, filters)) {
        this.byUsername.delete(key);
        this.clientSettingsByUserId.delete(user.id);
      }
    }
  }

  async getClientSettings(userId: string): Promise<Record<string, unknown> | null> {
    return this.clientSettingsByUserId.get(userId) ?? null;
  }

  // The three methods below are single statements in Postgres. Here they read and write with no
  // `await` in between, so concurrent callers interleave the same way: one at a time.
  private mutate(userId: string, change: (user: User) => User | null): boolean {
    for (const [key, user] of this.byUsername.entries()) {
      if (user.id !== userId) {
        continue;
      }
      const next = change(user);
      if (next) {
        this.byUsername.set(key, next);
      }
      return next !== null;
    }
    return false;
  }

  async claimTotpStep(userId: string, step: number): Promise<boolean> {
    return this.mutate(userId, (user) => {
      const last = user.totp.totpLastStep;
      return last !== null && last >= step ? null : user.withTotp(user.totp.withLastStep(step));
    });
  }

  async recordMfaFailure(userId: string, maxFailures: number, lockedUntil: Date): Promise<void> {
    this.mutate(userId, (user) => {
      const count = user.totp.multifactorFailedCount + 1;
      const until = count >= maxFailures ? lockedUntil : user.totp.multifactorLockedUntil;
      return user.withTotp(user.totp.withFailure(count, until));
    });
  }

  async clearMfaFailures(userId: string): Promise<boolean> {
    return this.mutate(userId, (user) =>
      user.totp.isLocked() ? null : user.withTotp(user.totp.withResetFailures())
    );
  }

  async saveClientSettings(
    userId: string,
    value: Record<string, unknown> | null
  ): Promise<Record<string, unknown> | null> {
    this.clientSettingsByUserId.set(userId, value);
    return value;
  }

  private matches(user: User, filters: UserFilters): boolean {
    if (filters.id !== undefined && user.id !== filters.id) {
      return false;
    }
    if (
      filters.username !== undefined &&
      user.username.toString() !== filters.username.toString()
    ) {
      return false;
    }
    if (filters.role !== undefined && user.role !== filters.role) {
      return false;
    }
    if (
      filters.multifactorEnabled !== undefined &&
      user.multifactorEnabled !== filters.multifactorEnabled
    ) {
      return false;
    }
    if (filters.search !== undefined && filters.search.length > 0) {
      const needle = filters.search.toLowerCase();
      if (!user.username.toString().toLowerCase().includes(needle)) {
        return false;
      }
    }

    return true;
  }
}
