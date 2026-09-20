import { z } from "zod";

export const accountFileDownloadQuerySchema = z.object({
  statementDate: z.string().min(1, { message: "Statement date is required." }),
  format: z.string().min(1, { message: "Format is required." }),
});
