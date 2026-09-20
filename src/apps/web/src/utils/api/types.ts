export type Pagination = {
  limit?: number;
  offset?: number;
};

export type ListData<T> = {
  items: T[];
  total: number;
};

export class ApiError extends Error {
  readonly status: number;
  readonly code?: string;
  readonly field?: string;

  constructor(status: number, message: string, code?: string, field?: string) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.field = field;
  }
}
