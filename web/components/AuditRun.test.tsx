// Audit run page: findings by day, steps in words, status chip, note on blur.
// Mocks only the server-action boundary.

import { afterEach, beforeEach, describe, expect, it, mock } from "bun:test";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { Audit, Finding } from "@/lib/audit_contract";

type Saved = { ok: true; data: Finding } | { ok: false; error: string };
const saveAuditNote = mock(async (_id: number, _note: string): Promise<Saved> => ({ ok: true, data: {} as Finding }));
mock.module("@/app/actions-audit", () => ({ saveAuditNote }));
const { AuditRun, describeStep } = await import("./AuditRun");

const finding = (over: Partial<Finding>): Finding => ({
  id: 1,
  audit_id: 7,
  day: "2026-11-02",
  check: "short_text",
  title: "Text too short",
  evidence: ["ABC-1: fix"],
  steps: [],
  expect: [],
  note: null,
  status: "open",
  result: null,
  error: null,
  ...over,
});

const audit = (findings: Finding[]): Audit => ({
  id: 7,
  created_at: "2026-11-09T08:00:00Z",
  period: { kind: "week", start: "2026-11-02", end: "2026-11-08" },
  summary: [],
  findings,
});

beforeEach(() => saveAuditNote.mockClear());
afterEach(cleanup);

describe("describeStep", () => {
  const b = { ref: "id", id: 12 } as const;
  it("words each step kind", () => {
    expect(describeStep({ kind: "assign", block: b, ticket: { ref: "key", key: "ABC-1" } })).toBe("Put block 12 on ABC-1");
    expect(describeStep({ kind: "assign", block: b, ticket: null })).toBe("Take block 12 off its ticket");
    expect(describeStep({ kind: "split", block: b, first_minutes: 30 })).toBe("Split block 12 after 30 min");
    expect(describeStep({ kind: "duration", block: b, minutes: 90 })).toBe("Make block 12 90 min long");
    expect(describeStep({ kind: "describe", block: b, description: "Lagaði þýðingu" })).toBe(
      "Describe block 12 as “Lagaði þýðingu”",
    );
    expect(describeStep({ kind: "personal", block: b, is_personal: true })).toBe("Mark block 12 personal");
    expect(describeStep({ kind: "personal", block: b, is_personal: false })).toBe("Mark block 12 as work");
    expect(describeStep({ kind: "pin_hours", day: "2026-11-02", ticket: { ref: "key", key: "ABC-1" }, seconds: 5400 })).toBe(
      "Pin 1.5 h on ABC-1 for 2026-11-02",
    );
    expect(describeStep({ kind: "pin_hours", day: "2026-11-02", ticket: { ref: "key", key: "ABC-1" }, seconds: null })).toBe(
      "Remove the pin on ABC-1 for 2026-11-02",
    );
    expect(describeStep({ kind: "create_ticket", summary: "Nýtt verk", description: "", account_id: "5" })).toBe(
      "Create ticket “Nýtt verk”",
    );
    expect(describeStep({ kind: "scale_day", day: "2026-11-02", candidates: ["A-1", "A-2"] })).toBe(
      "Scale 2026-11-02 to 8 h across A-1, A-2",
    );
  });

  it("words split halves and created tickets by step number", () => {
    expect(
      describeStep({
        kind: "assign",
        block: { ref: "split_tail", step: 2 },
        ticket: { ref: "created", step: 1 },
      }),
    ).toBe("Put the second half of the split in step 2 on the ticket from step 1");
    expect(describeStep({ kind: "duration", block: { ref: "split_head", step: 0 }, minutes: 30 })).toBe(
      "Make the first half of the split in step 0 30 min long",
    );
  });
});

describe("AuditRun", () => {
  it("groups findings under their day, in day order", () => {
    render(
      <AuditRun
        audit={audit([
          finding({ id: 2, day: "2026-11-04", title: "Later" }),
          finding({ id: 1, day: "2026-11-02", title: "Earlier" }),
          finding({ id: 3, day: "2026-11-04", title: "Same day" }),
        ])}
      />,
    );
    const heads = screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);
    expect(heads).toEqual(["Mon 2 Nov", "Wed 4 Nov"]);
    const titles = screen.getAllByRole("heading", { level: 3 }).map((h) => h.textContent);
    expect(titles).toEqual(["Earlier", "Later", "Same day"]);
  });

  it("shows check, evidence, steps in words and the status chip", () => {
    render(
      <AuditRun
        audit={audit([
          finding({
            check: "weird_text",
            evidence: ["Lagaði þýðingu á æfingu"],
            steps: [{ kind: "split", block: { ref: "id", id: 4 }, first_minutes: 30 }],
            status: "stale",
          }),
        ])}
      />,
    );
    expect(screen.getByText("weird_text")).toBeTruthy();
    expect(screen.getByText("Lagaði þýðingu á æfingu")).toBeTruthy();
    expect(screen.getByText("Split block 4 after 30 min")).toBeTruthy();
    expect(screen.getByText("stale").className).toContain("au-chip--stale");
  });

  it("shows the failure message of a failed finding", () => {
    render(<AuditRun audit={audit([finding({ status: "failed", error: "Jira said no" })])} />);
    expect(screen.getByText("failed")).toBeTruthy();
    expect(screen.getByText("Jira said no")).toBeTruthy();
  });

  it("shows an empty state when the audit found nothing", () => {
    render(<AuditRun audit={audit([])} />);
    expect(screen.getByText("Nothing to flag in this period.")).toBeTruthy();
  });

  it("preloads the stored note", () => {
    render(<AuditRun audit={audit([finding({ note: "Spurðu Jón" })])} />);
    expect((screen.getByLabelText("Note") as HTMLTextAreaElement).value).toBe("Spurðu Jón");
  });

  it("saves the typed note on blur, Icelandic untouched", async () => {
    render(<AuditRun audit={audit([finding({ id: 9 })])} />);
    const box = screen.getByLabelText("Note");
    fireEvent.change(box, { target: { value: "Þetta er rétt, ég gerði æfingu í ðag" } });
    fireEvent.blur(box);
    await waitFor(() => expect(saveAuditNote).toHaveBeenCalledTimes(1));
    expect(saveAuditNote).toHaveBeenCalledWith(9, "Þetta er rétt, ég gerði æfingu í ðag");
  });

  it("does not save when the note is unchanged (catches save-on-every-blur)", () => {
    render(<AuditRun audit={audit([finding({ note: "same" })])} />);
    fireEvent.blur(screen.getByLabelText("Note"));
    expect(saveAuditNote).not.toHaveBeenCalled();
  });

  it("saves an emptied box so the note can be cleared", async () => {
    render(<AuditRun audit={audit([finding({ id: 9, note: "old" })])} />);
    const box = screen.getByLabelText("Note");
    fireEvent.change(box, { target: { value: "" } });
    fireEvent.blur(box);
    await waitFor(() => expect(saveAuditNote).toHaveBeenCalledWith(9, ""));
  });

  it("shows the error when saving fails (catches swallowed error)", async () => {
    saveAuditNote.mockImplementationOnce(async () => ({ ok: false, error: "daemon down" }));
    render(<AuditRun audit={audit([finding({ id: 9 })])} />);
    const box = screen.getByLabelText("Note");
    fireEvent.change(box, { target: { value: "x" } });
    fireEvent.blur(box);
    expect((await screen.findByRole("alert")).textContent).toContain("daemon down");
  });
});
