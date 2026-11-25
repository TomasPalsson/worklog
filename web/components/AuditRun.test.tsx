// Audit run page: findings by day, steps in words, status chip, note on blur.
// Mocks only the server-action boundary.

import { afterEach, beforeEach, describe, expect, it, mock } from "bun:test";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { Audit, Finding, Step } from "@/lib/audit_contract";

type Saved = { ok: true; data: Finding } | { ok: false; error: string };
const saveAuditNote = mock(async (_id: number, _note: string): Promise<Saved> => ({ ok: true, data: {} as Finding }));
mock.module("@/app/actions-audit", () => ({ saveAuditNote }));
const callImpl = mock(async (_m: string, _p: string, _b?: unknown): Promise<unknown> => ({}));
const realDaemon = { ...(await import("@/lib/daemon")) };
mock.module("@/lib/daemon", () => ({
  ...realDaemon,
  call: (m: string, p: string, b?: unknown) => callImpl(m, p, b),
}));
const realNav = { ...(await import("next/navigation")) };
const notFound = mock(() => {
  throw new Error("NEXT_NOT_FOUND");
});
mock.module("next/navigation", () => ({ ...realNav, notFound }));
const { AuditRun, describeStep } = await import("./AuditRun");
const { default: AuditRunPage } = await import("@/app/audit/[id]/page");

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
    expect(describeStep({ kind: "assign", block: b, ticket: { ref: "key", key: "ABC-1" } })).toBe("Move block 12 to ABC-1");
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

  const at = (h: number, m: number) => new Date(2026, 10, 2, h, m).toISOString();
  const fp = [{ block_id: 42183, started_at: at(8, 57), ended_at: at(9, 22), jira_issue: null }];

  it("names the block time from expect, in local HH:MM–HH:MM", () => {
    expect(describeStep({ kind: "assign", block: { ref: "id", id: 42183 }, ticket: { ref: "key", key: "GENAI-2205" } }, [], fp)).toBe(
      "Move block 42183 (08:57–09:22) to GENAI-2205",
    );
  });

  it("leaves the time out when expect has no fingerprint for that block", () => {
    expect(describeStep({ kind: "assign", block: { ref: "id", id: 99 }, ticket: { ref: "key", key: "A-1" } }, [], fp)).toBe(
      "Move block 99 to A-1",
    );
  });

  it("words split halves as first/second part of the split block", () => {
    const f4 = [{ block_id: 4, started_at: at(9, 0), ended_at: at(9, 30), jira_issue: null }];
    const steps: Step[] = [
      { kind: "split", block: { ref: "id", id: 4 }, first_minutes: 15 },
      { kind: "duration", block: { ref: "split_head", step: 0 }, minutes: 30 },
      { kind: "assign", block: { ref: "split_tail", step: 0 }, ticket: { ref: "created", step: 1 } },
    ];
    expect(describeStep(steps[2], steps, f4)).toBe("Move the second part of block 4 (09:00–09:30) to the ticket from step 1");
    expect(describeStep(steps[1], steps, f4)).toBe("Make the first part of block 4 (09:00–09:30) 30 min long");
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

describe("audit run page", () => {
  const page = async () => render(await AuditRunPage({ params: Promise.resolve({ id: "7" }) }));
  beforeEach(() => notFound.mockClear());

  it("shows the daemon error text and a retry link, not a 404", async () => {
    callImpl.mockImplementationOnce(async () => {
      throw new realDaemon.DaemonError("daemon request timed out", 0);
    });
    await page();
    expect(notFound).not.toHaveBeenCalled();
    expect(screen.getByRole("alert").textContent).toContain("daemon request timed out");
    expect(screen.getByRole("link", { name: "Retry" }).getAttribute("href")).toBe("/audit/7");
  });

  it("is a 404 only when the daemon says the audit is unknown", async () => {
    callImpl.mockImplementationOnce(async () => {
      throw new realDaemon.DaemonError("audit 7 not found", 404);
    });
    await expect(page()).rejects.toThrow("NEXT_NOT_FOUND");
    expect(notFound).toHaveBeenCalledTimes(1);
  });

  it("renders the audit when the daemon answers", async () => {
    callImpl.mockImplementationOnce(async () => audit([finding({ title: "Hello" })]));
    await page();
    expect(screen.getByRole("heading", { level: 3 }).textContent).toBe("Hello");
  });
});
