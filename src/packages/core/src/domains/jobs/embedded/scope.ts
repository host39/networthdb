export type JobScopeJson = {
  accountId?: string;
  financialYear?: string;
  ruleId?: string;
  groupId?: string;
};

export class JobScope {
  constructor(
    public readonly accountId: string | null,
    public readonly financialYear: string | null,
    public readonly ruleId: string | null,
    public readonly groupId: string | null
  ) {}

  static empty(): JobScope {
    return new JobScope(null, null, null, null);
  }

  static create(
    props: {
      accountId?: string | null;
      financialYear?: string | null;
      ruleId?: string | null;
      groupId?: string | null;
    } = {}
  ): JobScope {
    return new JobScope(
      props.accountId ?? null,
      props.financialYear ?? null,
      props.ruleId ?? null,
      props.groupId ?? null
    );
  }

  static toScope(data: Record<string, unknown> | null | undefined): JobScope {
    if (!data) {
      return JobScope.empty();
    }

    const accountId =
      typeof data.accountId === "string" && data.accountId.length > 0 ? data.accountId : null;
    const financialYear =
      typeof data.financialYear === "string" && data.financialYear.length > 0
        ? data.financialYear
        : null;
    const ruleId = typeof data.ruleId === "string" && data.ruleId.length > 0 ? data.ruleId : null;
    const groupId =
      typeof data.groupId === "string" && data.groupId.length > 0 ? data.groupId : null;

    return new JobScope(accountId, financialYear, ruleId, groupId);
  }

  toJson(): JobScopeJson {
    const result: JobScopeJson = {};
    if (this.accountId) {
      result.accountId = this.accountId;
    }
    if (this.financialYear) {
      result.financialYear = this.financialYear;
    }
    if (this.ruleId) {
      result.ruleId = this.ruleId;
    }
    if (this.groupId) {
      result.groupId = this.groupId;
    }
    return result;
  }

  toCanonicalJson(): string {
    const dict = this.toJson();
    const keys = Object.keys(dict).sort();
    const sorted: JobScopeJson = {};
    for (const key of keys) {
      const value = dict[key as keyof JobScopeJson];
      if (value !== undefined) {
        sorted[key as keyof JobScopeJson] = value;
      }
    }
    return JSON.stringify(sorted);
  }
}
