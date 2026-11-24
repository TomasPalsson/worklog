"use server";

import { revalidatePath } from "next/cache";
import type { Finding } from "@/lib/audit_contract";
import { saveAuditNote as save } from "@/lib/daemonAudit";
import type { ActionResult } from "./actions";

/** An empty box clears the note; anything else is stored exactly as typed. */
export async function saveAuditNote(findingId: number, note: string): Promise<ActionResult<Finding>> {
  if (!Number.isInteger(findingId) || findingId <= 0) return { ok: false, error: "invalid finding id" };
  try {
    const data = await save(findingId, note === "" ? null : note);
    try {
      revalidatePath("/audit", "layout");
    } catch (e) {
      return { ok: false, error: `write succeeded but page refresh failed: ${(e as Error).message}` };
    }
    return { ok: true, data };
  } catch (e) {
    return { ok: false, error: (e as Error).message || "unknown error" };
  }
}
