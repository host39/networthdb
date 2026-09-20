import {
  API,
  apiPath,
  jobCreatedSchema,
  ruleListSchema,
  ruleSchema,
  testRuleSchema,
} from "@ndb/platform";
import { authedRequest } from "@web/utils/api/routes/auth";
import type { JobCreatedResponse } from "@web/utils/api/routes/jobs/types";
import type {
  ApplyRulesBody,
  CreateRuleBody,
  PatchRuleBody,
  RuleApi,
  TestRuleBody,
  TestRuleResponse,
} from "@web/utils/api/routes/rules/types";

export async function fetchRules(params: {
  groupId: string;
  limit?: number;
  offset?: number;
}): Promise<{ items: RuleApi[]; total: number }> {
  return authedRequest(API.rules.list, {
    params: {
      groupId: params.groupId,
      limit: params.limit,
      offset: params.offset,
    },
    schema: ruleListSchema,
  });
}

export async function fetchRule(ruleId: string): Promise<RuleApi> {
  const response = await authedRequest(apiPath(API.rules.get, { ruleId }), {
    schema: ruleSchema,
  });
  return response.data;
}

export async function createRule(body: CreateRuleBody): Promise<RuleApi> {
  const response = await authedRequest(API.rules.create, {
    method: "POST",
    body,
    schema: ruleSchema,
  });
  return response.data;
}

export async function patchRule(ruleId: string, body: PatchRuleBody): Promise<RuleApi> {
  const response = await authedRequest(apiPath(API.rules.patch, { ruleId }), {
    method: "PATCH",
    body,
    schema: ruleSchema,
  });
  return response.data;
}

export async function deleteRule(ruleId: string): Promise<void> {
  await authedRequest(apiPath(API.rules.delete, { ruleId }), { method: "DELETE" });
}

export async function applyRule(
  ruleId: string,
  body: ApplyRulesBody = { dryRun: false }
): Promise<JobCreatedResponse> {
  const response = await authedRequest(apiPath(API.rules.apply, { ruleId }), {
    method: "POST",
    body,
    schema: jobCreatedSchema,
  });
  return response.data;
}

export async function testRule(ruleId: string, body: TestRuleBody): Promise<TestRuleResponse> {
  const response = await authedRequest(apiPath(API.rules.test, { ruleId }), {
    method: "POST",
    body,
    schema: testRuleSchema,
  });
  return response.data;
}
