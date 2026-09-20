import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { Account } from "@core/domains/account/entities/account";
import { AccountService } from "@core/domains/account/services/account-service";
import { StatementService } from "@core/domains/account/statements/services/statement-service";
import { JobRunnerService } from "@core/domains/jobs/services/job-runner-service";
import { SourcesService } from "@core/domains/sources/services/sources-service";
import { User, Username } from "@core/domains/user/entities/user/index";
import { InMemoryAccountRepository } from "@core/tests/fakes/in-memory-account-repository";
import { InMemoryJobRepository } from "@core/tests/fakes/in-memory-job-repository";
import { InMemorySourcesRepository } from "@core/tests/fakes/in-memory-sources-repository";
import { InMemoryUserRepository } from "@core/tests/fakes/in-memory-user-repository";
import { nullUserDataKeyLoader } from "@core/tests/fakes/null-user-data-key-loader";
import {
  initTestStatementsEngine,
  shutdownTestStatementsEngine,
  testStatementsServices,
} from "@tests/bootstrap/helpers/statements-compute";

const ACCOUNT_NUMBER_SAMPLE = "abc.def";

describe("StatementService", () => {
  let actor: User;
  let account: Account;
  let service: StatementService;

  beforeAll(async () => {
    initTestStatementsEngine({
      filestorePath: `/tmp/networthdb-statement-test-${process.pid}`,
      encryptAtRest: false,
    });

    const users = new InMemoryUserRepository();
    const passwordHash = "stub-password-hash";
    actor = await users.create(
      new User(
        crypto.randomUUID(),
        Username.parse("alice"),
        passwordHash,
        "user",
        false,
        new Date()
      )
    );

    const accountRepository = new InMemoryAccountRepository();
    const jobRunner = new JobRunnerService(new InMemoryJobRepository(), 1);
    const statements = testStatementsServices();
    service = new StatementService(statements, accountRepository, jobRunner, nullUserDataKeyLoader);

    const accounts = new AccountService(
      accountRepository,
      new SourcesService(new InMemorySourcesRepository()),
      jobRunner,
      nullUserDataKeyLoader,
      statements
    );
    const created = await accounts.create(actor, "aal1", {
      bank: "onecard",
      accountType: "credit_card",
      openingDate: "2020-01-15",
      closingDate: "2024-12-31",
      accountNumber: ACCOUNT_NUMBER_SAMPLE,
      passwords: [],
    });
    account = created;
  });

  test("deleteArtifacts succeeds when no on-disk artifacts exist", async () => {
    const account = Account.create({
      userId: actor.id,
      bank: "onecard",
      accountType: "credit_card",
      openingDate: "2020-01-15",
      accountNumber: "abc.def",
      passwords: [],
    });

    await expect(service.deleteArtifacts(actor.id, account)).resolves.toBeUndefined();
  });

  test("listBanks includes OneCard", () => {
    const banks = service.listBanks(actor, "aal2");
    expect(banks.some((bank) => bank.bank === "onecard")).toBe(true);
  });

  test("getMetadata returns calendar and empty metadata", async () => {
    const metadata = await service.getMetadata(actor, "aal2", account.id);
    expect(metadata.calendarStart).toBe("2020-01-15");
    expect(metadata.calendarEnd).toBe("2024-12-31");
    expect(metadata.calendarEndSource).toBe("configured");
    expect(metadata.closingDateConfigured).toBe(true);
    expect(metadata.statementYearLayout).toBe("calendar_year");
    expect(metadata.statements.available).toBe(false);
    expect(metadata.calendarYearSections.length).toBeGreaterThan(0);
    expect(metadata.calendarYearSections[0]?.yearKey).toBe("2020");
  });

  test("getMetadata uses fiscal year sections for ICICI", async () => {
    const accountRepository = new InMemoryAccountRepository();
    const jobRunner = new JobRunnerService(new InMemoryJobRepository(), 1);
    const statements = testStatementsServices();
    const localService = new StatementService(
      statements,
      accountRepository,
      jobRunner,
      nullUserDataKeyLoader
    );
    const accounts = new AccountService(
      accountRepository,
      new SourcesService(new InMemorySourcesRepository()),
      jobRunner,
      nullUserDataKeyLoader,
      statements
    );
    const icici = await accounts.create(actor, "aal1", {
      bank: "icici",
      accountType: "credit_card",
      openingDate: "2024-01-15",
      closingDate: "2025-05-31",
      accountNumber: "icici.fy",
      passwords: [],
    });

    const metadata = await localService.getMetadata(actor, "aal2", icici.id);
    expect(metadata.statementYearLayout).toBe("fiscal_year");
    expect(metadata.calendarYearSections.map((section) => section.yearKey)).toEqual([
      "FY23-2024",
      "FY24-2025",
      "FY25-2026",
    ]);
  });

  afterAll(async () => {
    await shutdownTestStatementsEngine();
  });
});
