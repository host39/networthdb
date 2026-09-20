import { API, apiPath, categoryListSchema, categorySchema } from "@ndb/platform";
import { authedRequest } from "@web/utils/api/routes/auth";
import type {
  CategoryApi,
  CreateCategoryBody,
  PatchCategoryBody,
} from "@web/utils/api/routes/categories/types";

export async function fetchCategories(params?: {
  q?: string;
  parentId?: string;
  limit?: number;
  offset?: number;
}): Promise<{ items: CategoryApi[]; total: number }> {
  return authedRequest(API.categories.list, {
    params,
    schema: categoryListSchema,
  });
}

export async function createCategory(body: CreateCategoryBody): Promise<CategoryApi> {
  const response = await authedRequest(API.categories.create, {
    method: "POST",
    body,
    schema: categorySchema,
  });
  return response.data;
}

export async function updateCategory(
  categoryId: string,
  body: PatchCategoryBody
): Promise<CategoryApi> {
  const response = await authedRequest(apiPath(API.categories.patch, { categoryId }), {
    method: "PATCH",
    body,
    schema: categorySchema,
  });
  return response.data;
}

export async function deleteCategory(categoryId: string): Promise<void> {
  await authedRequest(apiPath(API.categories.delete, { categoryId }), {
    method: "DELETE",
  });
}
