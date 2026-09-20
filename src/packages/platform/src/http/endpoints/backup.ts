import { BACKUP_ZIP_PASSWORD_MIN_LEN } from "@core/domains/account/backup/constants";

export { BACKUP_ZIP_PASSWORD_MIN_LEN };

import { detailsResponseSchema } from "@platform/http/envelopes";
import { z } from "zod";

export const backupExportBodySchema = z.object({
  password: z.string().min(BACKUP_ZIP_PASSWORD_MIN_LEN),
});

export const backupExportStatusSchema = detailsResponseSchema(
  z.object({
    current: z
      .object({
        filename: z.string(),
        bytes: z.number().int().nonnegative(),
        createdAt: z.string(),
        expiresAt: z.string(),
      })
      .nullable(),
    activeJobId: z.string().uuid().nullable(),
    activeImportJobId: z.string().uuid().nullable(),
  })
);
