import type { ApplyBody, Audit, AuditListItem, Finding } from "./audit_contract";
import { call } from "./daemon";

export async function fetchAudits(): Promise<AuditListItem[]> {
  return call("GET", "/audit/runs");
}

export async function fetchAudit(id: number): Promise<Audit> {
  return call("GET", `/audit/runs/${id}`);
}

export async function saveAuditNote(id: number, note: string | null): Promise<Finding> {
  return call("POST", `/audit/findings/${id}/note`, { note });
}

export async function applyAudit(id: number, body: ApplyBody): Promise<Audit> {
  return call("POST", `/audit/runs/${id}/apply`, body);
}
