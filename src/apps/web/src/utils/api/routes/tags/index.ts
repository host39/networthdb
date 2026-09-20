import { API, apiPath, tagListSchema, tagSchema } from "@ndb/platform";
import { authedRequest } from "@web/utils/api/routes/auth";
import type { CreateTagBody, PatchTagBody, TagApi } from "@web/utils/api/routes/tags/types";

export async function fetchTags(params?: {
  q?: string;
  limit?: number;
  offset?: number;
}): Promise<{ items: TagApi[]; total: number }> {
  return authedRequest(API.tags.list, { params, schema: tagListSchema });
}

export async function createTag(body: CreateTagBody): Promise<TagApi> {
  const response = await authedRequest(API.tags.create, {
    method: "POST",
    body,
    schema: tagSchema,
  });
  return response.data;
}

export async function updateTag(tagId: string, body: PatchTagBody): Promise<TagApi> {
  const response = await authedRequest(apiPath(API.tags.patch, { tagId }), {
    method: "PATCH",
    body,
    schema: tagSchema,
  });
  return response.data;
}

export async function deleteTag(tagId: string): Promise<void> {
  await authedRequest(apiPath(API.tags.delete, { tagId }), { method: "DELETE" });
}
