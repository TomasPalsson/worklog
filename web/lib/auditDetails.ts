import type { Finding } from "@/lib/audit_contract";
import type { Block, TicketDetail } from "@/lib/types";

export type TicketBrief = Pick<TicketDetail, "key" | "summary" | "status" | "status_category" | "updated">;
export type AuditDetails = {
  blocks: Record<number, Block>;
  tickets: Record<string, TicketBrief>;
  /** Current stored line text, by `lineTextKey(day, ticket)`; absent = not fetched. */
  lineTexts: Record<string, string | null>;
};

export const lineTextKey = (day: string, ticket: string) => `${day}|${ticket}`;

export const blockIdsOf = (f: Finding): number[] => [
  ...new Set([
    ...f.expect.map((e) => e.block_id),
    ...f.steps.flatMap((s) => ("block" in s && s.block.ref === "id" ? [s.block.id] : [])),
  ]),
];

export const proposedKeysOf = (f: Finding): string[] =>
  f.steps.flatMap((s) =>
    s.kind === "assign" && s.ticket?.ref === "key"
      ? [s.ticket.key]
      : s.kind === "line_text" && s.ticket.ref === "key"
        ? [s.ticket.key]
        : [],
  );

const words = (s: string) => new Set(s.toLowerCase().match(/[\p{L}\p{N}]{3,}/gu) ?? []);
const day = (iso: string) => iso.slice(0, 10);

/** Marks for the block's current ticket: done before the block's day, or a title with no word in common with the block. */
export function marksFor(b: Block, t: TicketBrief | undefined, blockDay: string): string[] {
  if (!t) return [];
  const marks: string[] = [];
  if (t.status_category === "done" && t.updated && day(t.updated) < blockDay) marks.push("Ticket was Done before this day");
  const own = words(`${b.description ?? ""} ${b.project ?? b.project_path ?? ""}`);
  if (![...words(t.summary)].some((w) => own.has(w))) marks.push("Ticket title shares no word with the block text or folder");
  return marks;
}

