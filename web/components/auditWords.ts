import {
  type BlockFingerprint,
  type BlockRef,
  type Finding,
  type Step,
  type TicketRef,
  TARGET_DAY_SECONDS,
} from "@/lib/audit_contract";
import { formatRange } from "@/lib/format";
import { shortDay } from "./Unbilled";


export const hours = (s: number) => `${Number((s / 3600).toFixed(2))}`;

export type Ctx = { steps: Step[]; expect: BlockFingerprint[] };

function blockId(b: BlockRef, steps: Step[]): number | null {
  if (b.ref === "id") return b.id;
  const origin = steps[b.step];
  return origin && "block" in origin ? blockId(origin.block, steps) : null;
}

export function block(b: BlockRef, { steps, expect }: Ctx): string {
  if (b.ref === "id") return withTime(`block ${b.id}`, b.id, expect);
  const id = blockId(b, steps);
  const half = b.ref === "split_head" ? "first" : "second";
  const of = id === null ? `the split in step ${b.step + 1}` : withTime(`block ${id}`, id, expect);
  return `the ${half} part of ${of}`;
}

function withTime(label: string, id: number, expect: BlockFingerprint[]): string {
  const fp = expect.find((e) => e.block_id === id);
  return fp ? formatRange(fp.started_at, fp.ended_at) : label;
}

export function ticket(t: TicketRef): string {
  return t.ref === "key" ? t.key : `the ticket from step ${t.step + 1}`;
}



const upper = (s: string) => s[0].toUpperCase() + s.slice(1);

/** One sentence per step, worded as the Fix list is; a scale names only the picked tickets. */
export function fixSteps(f: Finding, scale: string[]): string[] {
  const steps = f.steps.map((s) => (s.kind === "scale_day" ? { ...s, candidates: s.candidates.filter((k) => scale.includes(k)) } : s));
  return steps.map((s) => describeStep(s, steps, f.expect));
}

export function describeStep(s: Step, steps: Step[] = [], expect: BlockFingerprint[] = []): string {
  const c = { steps, expect };
  switch (s.kind) {
    case "assign":
      return s.ticket
        ? upper(`move ${block(s.block, c)} to ${ticket(s.ticket)}`)
        : upper(`take ${block(s.block, c)} off its ticket`);
    case "split":
      return upper(`split ${block(s.block, c)} after ${s.first_minutes} min`);
    case "duration":
      return upper(`make ${block(s.block, c)} ${s.minutes} min long`);
    case "describe":
      return upper(`describe ${block(s.block, c)} as “${s.description}”`);
    case "personal":
      return upper(`mark ${block(s.block, c)} ${s.is_personal ? "personal" : "as work"}`);
    case "pin_hours":
      return s.seconds === null
        ? `Remove the pin on ${ticket(s.ticket)} for ${shortDay(s.day)}`
        : `Pin ${hours(s.seconds)} h on ${ticket(s.ticket)} for ${shortDay(s.day)}`;
    case "line_text":
      return `Set the Tempo text of ${ticket(s.ticket)} on ${shortDay(s.day)}`;
    case "create_ticket":
      return `Create ticket “${s.summary}”`;
    case "scale_day":
      return `Scale ${shortDay(s.day)} to ${hours(TARGET_DAY_SECONDS)} h across ${s.candidates.join(", ")}`;
  }
}

const list = (xs: string[]) => (xs.length < 2 ? xs.join("") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`);
