// Audit run page: findings by day, steps in words, status chip, note on blur.
// Mocks only the server-action boundary.

import { afterEach, beforeEach, describe, expect, it, mock } from "bun:test";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ApplyItem, Audit, Finding, Step } from "@/lib/audit_contract";

type Saved = { ok: true; data: Finding } | { ok: false; error: string };
const saveAuditNote = mock(async (_id: number, _note: string): Promise<Saved> => ({ ok: true, data: {} as Finding }));
type Applied = { ok: true; data: Audit } | { ok: false; error: string };
const applyAudit = mock(async (_id: number, _items: ApplyItem[]): Promise<Applied> => ({ ok: false, error: "unset" }));
mock.module("@/app/actions-audit", () => ({ saveAuditNote, applyAudit }));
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
const { AuditList } = await import("./AuditList");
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

beforeEach(() => {
  saveAuditNote.mockClear();
  applyAudit.mockReset();
});

/** Opens the collapsed note (button name differs by whether a note exists) and returns the box. */
function openNote(name: "Add note" | "Edit note" = "Add note") {
  fireEvent.click(screen.getByRole("button", { name }));
  return screen.getByLabelText("Note") as HTMLTextAreaElement;
}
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
      "Pin 1.5 h on ABC-1 for Mon 2 Nov",
    );
    expect(describeStep({ kind: "pin_hours", day: "2026-11-02", ticket: { ref: "key", key: "ABC-1" }, seconds: null })).toBe(
      "Remove the pin on ABC-1 for Mon 2 Nov",
    );
    expect(describeStep({ kind: "create_ticket", summary: "Nýtt verk", description: "", account_id: "5" })).toBe(
      "Create ticket “Nýtt verk”",
    );
    expect(describeStep({ kind: "scale_day", day: "2026-11-02", candidates: ["A-1", "A-2"] })).toBe(
      "Scale Mon 2 Nov to 8 h across A-1, A-2",
    );
  });

  const at = (h: number, m: number) => new Date(2026, 10, 2, h, m).toISOString();
  const fp = [{ block_id: 42183, started_at: at(8, 57), ended_at: at(9, 22), jira_issue: null }];

  it("names the block time from expect, in local HH:MM–HH:MM", () => {
    expect(describeStep({ kind: "assign", block: { ref: "id", id: 42183 }, ticket: { ref: "key", key: "GENAI-2205" } }, [], fp)).toBe(
      "Move 08:57–09:22 to GENAI-2205",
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
    expect(describeStep(steps[2], steps, f4)).toBe("Move the second part of 09:00–09:30 to the ticket from step 2");
    expect(describeStep(steps[1], steps, f4)).toBe("Make the first part of 09:00–09:30 30 min long");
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
    expect(screen.getByText("Odd text").getAttribute("title")).toBe("weird_text");
    expect(screen.getByText("Lagaði þýðingu á æfingu")).toBeTruthy();
    expect(screen.getByText("Split block 4 after 30 min")).toBeTruthy();
    expect(screen.getByText("Stale").className).toContain("au-chip--stale");
  });

  it("shows the failure message of a failed finding", () => {
    render(<AuditRun audit={audit([finding({ status: "failed", error: "Jira said no" })])} />);
    expect(screen.getByText("Failed")).toBeTruthy();
    expect(screen.getByText("Jira said no")).toBeTruthy();
  });

  it("shows an empty state when the audit found nothing", () => {
    render(<AuditRun audit={audit([])} />);
    expect(screen.getByText("Nothing to flag in this period.")).toBeTruthy();
  });

  it("preloads the stored note behind an Edit button", () => {
    render(<AuditRun audit={audit([finding({ note: "Spurðu Jón" })])} />);
    expect(openNote("Edit note").value).toBe("Spurðu Jón");
  });

  it("saves the typed note on blur, Icelandic untouched", async () => {
    render(<AuditRun audit={audit([finding({ id: 9 })])} />);
    const box = openNote();
    fireEvent.change(box, { target: { value: "Þetta er rétt, ég gerði æfingu í ðag" } });
    fireEvent.blur(box);
    await waitFor(() => expect(saveAuditNote).toHaveBeenCalledTimes(1));
    expect(saveAuditNote).toHaveBeenCalledWith(9, "Þetta er rétt, ég gerði æfingu í ðag");
  });

  it("does not save when the note is unchanged (catches save-on-every-blur)", () => {
    render(<AuditRun audit={audit([finding({ note: "same" })])} />);
    fireEvent.blur(openNote("Edit note"));
    expect(saveAuditNote).not.toHaveBeenCalled();
  });

  it("saves an emptied box so the note can be cleared", async () => {
    render(<AuditRun audit={audit([finding({ id: 9, note: "old" })])} />);
    const box = openNote("Edit note");
    fireEvent.change(box, { target: { value: "" } });
    fireEvent.blur(box);
    await waitFor(() => expect(saveAuditNote).toHaveBeenCalledWith(9, ""));
  });

  it("shows the error when saving fails (catches swallowed error)", async () => {
    saveAuditNote.mockImplementationOnce(async () => ({ ok: false, error: "daemon down" }));
    render(<AuditRun audit={audit([finding({ id: 9 })])} />);
    const box = openNote();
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

describe("step references", () => {
  it("count from 1 like the numbered list, also when the split's block is unknown (no step ?)", () => {
    const steps: Step[] = [{ kind: "split", block: { ref: "split_head", step: 5 }, first_minutes: 10 }];
    expect(describeStep({ kind: "duration", block: { ref: "split_tail", step: 0 }, minutes: 5 }, steps, [])).toBe(
      "Make the second part of the split in step 1 5 min long",
    );
  });
});

describe("note save state", () => {
  it("shows Saving… while the save runs, then Saved beside the collapsed note", async () => {
    let finish: (v: Saved) => void = () => {};
    saveAuditNote.mockImplementationOnce(() => new Promise<Saved>((r) => (finish = r)));
    render(<AuditRun audit={audit([finding({ id: 9 })])} />);
    const box = openNote();
    const status = () => document.querySelector(".au-save") as HTMLElement;
    expect(status().getAttribute("aria-live")).toBe("polite");
    fireEvent.change(box, { target: { value: "x" } });
    fireEvent.blur(box);
    await waitFor(() => expect(status().textContent).toBe("Saving…"));
    finish({ ok: true, data: {} as Finding });
    await waitFor(() => expect(status().textContent).toBe("Saved"));
    expect(screen.getByRole("button", { name: "Edit note" })).toBeTruthy();
  });

  it("clears Saved after 2 s", async () => {
    const real = globalThis.setTimeout;
    const timers: { fn: () => void; ms: number }[] = [];
    globalThis.setTimeout = ((fn: () => void, ms: number) => {
      timers.push({ fn, ms });
      return 0;
    }) as never;
    try {
      render(<AuditRun audit={audit([finding({ id: 9 })])} />);
      const box = openNote();
      fireEvent.change(box, { target: { value: "x" } });
      await act(async () => void fireEvent.blur(box));
      const status = () => document.querySelector(".au-save") as HTMLElement;
      expect(status().textContent).toBe("Saved");
      const t = timers.find((x) => x.ms === 2000);
      expect(t).toBeTruthy();
      await act(async () => t?.fn());
      expect(status().textContent).toBe("");
    } finally {
      globalThis.setTimeout = real;
    }
  });

  it("shows nothing on a blur with unchanged text", () => {
    render(<AuditRun audit={audit([finding({ id: 9, note: "same" })])} />);
    fireEvent.blur(openNote("Edit note"));
    expect((document.querySelector(".au-save") as HTMLElement).textContent).toBe("");
  });

  it("does not claim Saved when the save failed", async () => {
    saveAuditNote.mockImplementationOnce(async () => ({ ok: false, error: "nope" }));
    render(<AuditRun audit={audit([finding({ id: 9 })])} />);
    const box = openNote();
    fireEvent.change(box, { target: { value: "x" } });
    fireEvent.blur(box);
    await screen.findByRole("alert");
    expect((document.querySelector(".au-save") as HTMLElement).textContent).toBe("");
  });
});

describe("labels and groups", () => {
  it("labels Evidence and Fix groups, and counts findings per day with the singular", () => {
    render(
      <AuditRun
        audit={audit([
          finding({ id: 1, day: "2026-11-02", steps: [{ kind: "split", block: { ref: "id", id: 1 }, first_minutes: 5 }] }),
          finding({ id: 2, day: "2026-11-04" }),
          finding({ id: 3, day: "2026-11-04" }),
        ])}
      />,
    );
    expect(screen.getAllByText("Evidence", { selector: "p" })).toHaveLength(3);
    expect(screen.getByText("Fix", { selector: "p" })).toBeTruthy();
    expect(screen.getByText("1 finding")).toBeTruthy();
    expect(screen.getByText("2 findings")).toBeTruthy();
  });

  it("falls back to the raw id for an unknown check", () => {
    render(<AuditRun audit={audit([finding({ check: "brand_new_check" })])} />);
    expect(screen.getByText("brand_new_check")).toBeTruthy();
  });
});

describe("AuditList", () => {
  const item = (over: object) => ({
    id: 1,
    created_at: "2026-11-09T08:00:00Z",
    period: { kind: "week" as const, start: "2026-11-02", end: "2026-11-08" },
    findings: 1,
    open: 1,
    noted: 0,
    ...over,
  });

  it("says '1 finding' not '1 findings'", () => {
    render(<AuditList audits={[item({ findings: 1 }), item({ id: 2, findings: 0 }), item({ id: 3, findings: 3 })]} />);
    expect(screen.getByText(/^1 finding · /)).toBeTruthy();
    expect(screen.getByText(/^0 findings · /)).toBeTruthy();
    expect(screen.getByText(/^3 findings · /)).toBeTruthy();
  });

  it("offers Retry when the daemon is unreachable", () => {
    render(<AuditList audits={null} />);
    expect(screen.getByRole("link", { name: "Retry" }).getAttribute("href")).toBe("/audit");
  });
});

describe("audit run page header", () => {
  const page = async (a: Audit) => {
    callImpl.mockImplementationOnce(async () => a);
    render(await AuditRunPage({ params: Promise.resolve({ id: "7" }) }));
  };

  it("shows one date when start equals end, and the counts line", async () => {
    await page({
      ...audit([
        finding({ id: 1, status: "open", note: "Spurðu Jón" }),
        finding({ id: 2, status: "applied" }),
        finding({ id: 3, status: "open", note: "" }),
      ]),
      period: { kind: "day", start: "2026-11-03", end: "2026-11-03" },
    });
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Daily audit: Tue 3 Nov");
    expect(document.querySelector(".au-counts")?.textContent).toBe("3 findings · 2 open · 1 noted");
  });

  it("shows the range for a week and the singular count", async () => {
    await page(audit([finding({ status: "open" })]));
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Weekly audit: Mon 2 Nov – Sun 8 Nov");
    expect(document.querySelector(".au-counts")?.textContent).toBe("1 finding · 1 open · 0 noted");
  });
});

describe("period and status words", () => {
  it("writes the list period in the short day format", () => {
    render(
      <AuditList
        audits={[{ id: 1, created_at: "x", period: { kind: "week", start: "2026-11-02", end: "2026-11-08" }, findings: 1, open: 1, noted: 0 }]}
      />,
    );
    expect(screen.getByText("Mon 2 Nov – Sun 8 Nov")).toBeTruthy();
  });

  it("gives every status, open included, a sentence-case word and an icon or dot", () => {
    render(
      <AuditRun
        audit={audit(["open", "applied", "failed", "stale"].map((st, i) => finding({ id: i + 1, status: st as Finding["status"] })))}
      />,
    );
    const chips = [...document.querySelectorAll(".au-chip")];
    expect(chips.map((c) => c.textContent)).toEqual(["Open", "Applied", "Failed", "Stale"]);
    for (const c of chips) expect(c.querySelector("svg")).toBeTruthy();
  });

  it("shows the note-save error with an icon", async () => {
    saveAuditNote.mockImplementationOnce(async () => ({ ok: false, error: "nope" }));
    render(<AuditRun audit={audit([finding({ id: 9 })])} />);
    const box = openNote();
    fireEvent.change(box, { target: { value: "x" } });
    fireEvent.blur(box);
    expect((await screen.findByRole("alert")).querySelector("svg")).toBeTruthy();
  });
});

describe("collapsed note", () => {
  it("is collapsed by default: no textarea, an Add note button", () => {
    render(<AuditRun audit={audit([finding({})])} />);
    expect(screen.queryByLabelText("Note")).toBeNull();
    expect(screen.getByRole("button", { name: "Add note" })).toBeTruthy();
  });

  it("opens on click, keeps the label pairing and saves on blur", async () => {
    render(<AuditRun audit={audit([finding({ id: 4 })])} />);
    const box = openNote();
    expect(box.id).toBe("au-note-4");
    fireEvent.change(box, { target: { value: "Þórður" } });
    fireEvent.blur(box);
    await waitFor(() => expect(saveAuditNote).toHaveBeenCalledWith(4, "Þórður"));
  });

  it("shows an existing note as a one-line preview with Edit note", () => {
    render(<AuditRun audit={audit([finding({ note: "Spurðu Jón" })])} />);
    expect(screen.getByText("Spurðu Jón").className).toContain("au-preview");
    expect(screen.getByRole("button", { name: "Edit note" })).toBeTruthy();
  });

  it("collapses again when blurred empty with nothing saved", () => {
    render(<AuditRun audit={audit([finding({})])} />);
    fireEvent.blur(openNote());
    return waitFor(() => expect(screen.queryByLabelText("Note")).toBeNull());
  });

  it("Retry re-sends the typed text after a failed save", async () => {
    saveAuditNote.mockImplementationOnce(async () => ({ ok: false, error: "daemon down" }));
    render(<AuditRun audit={audit([finding({ id: 4 })])} />);
    const box = openNote();
    fireEvent.change(box, { target: { value: "Ég reyni aftur" } });
    fireEvent.blur(box);
    await screen.findByRole("alert");
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(saveAuditNote).toHaveBeenCalledTimes(2));
    expect(saveAuditNote.mock.calls[1]).toEqual([4, "Ég reyni aftur"]);
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  });

  it("keeps the check id out of sight, in the title only", () => {
    render(<AuditRun audit={audit([finding({ check: "weird_text" })])} />);
    const label = screen.getByText("Odd text");
    expect(label.getAttribute("title")).toBe("weird_text");
    expect(label.querySelector(".sr-only")).toBeNull(); // catches the raw id read out by a screen reader
    expect(document.querySelector("code")).toBeNull();
  });

  it("keeps Saved visible beside the preview after a non-empty save collapses the note", async () => {
    render(<AuditRun audit={audit([finding({ id: 4 })])} />);
    const box = openNote();
    fireEvent.change(box, { target: { value: "Þórður" } });
    await act(async () => void fireEvent.blur(box));
    expect(screen.queryByLabelText("Note")).toBeNull();
    const row = document.querySelector(".au-preview-row") as HTMLElement;
    expect(row.querySelector(".au-preview")?.textContent).toBe("Þórður");
    expect(row.querySelector(".au-save")?.textContent).toBe("Saved");
  });

  it("stays open with the error when the save fails (no collapse)", async () => {
    saveAuditNote.mockImplementationOnce(async () => ({ ok: false, error: "nope" }));
    render(<AuditRun audit={audit([finding({ id: 4 })])} />);
    const box = openNote();
    fireEvent.change(box, { target: { value: "x" } });
    await act(async () => void fireEvent.blur(box));
    expect(screen.getByLabelText("Note")).toBeTruthy();
    expect(screen.getByRole("alert")).toBeTruthy();
  });
});

describe("step sentences with and without a time", () => {
  const at = (h: number, m: number) => new Date(2026, 10, 2, h, m).toISOString();
  it("drops the block id when the range is known, keeps it otherwise", () => {
    const fp = [{ block_id: 7, started_at: at(8, 57), ended_at: at(9, 22), jira_issue: null }];
    const step: Step = { kind: "describe", block: { ref: "id", id: 7 }, description: "x" };
    expect(describeStep(step, [], fp)).toBe("Describe 08:57–09:22 as “x”");
    expect(describeStep({ ...step, block: { ref: "id", id: 8 } }, [], fp)).toBe("Describe block 8 as “x”");
  });
});

describe("list period kind", () => {
  it("writes the kind as words, not the raw id", () => {
    const base = { created_at: "x", findings: 0, open: 0, noted: 0 };
    render(
      <AuditList
        audits={[
          { ...base, id: 1, period: { kind: "day", start: "2026-11-03", end: "2026-11-03" } },
          { ...base, id: 2, period: { kind: "week", start: "2026-11-02", end: "2026-11-08" } },
          { ...base, id: 3, period: { kind: "billing_period", start: "2026-10-20", end: "2026-11-19" } },
        ]}
      />,
    );
    expect(screen.getByText("Daily audit")).toBeTruthy();
    expect(screen.getByText("Weekly audit")).toBeTruthy();
    expect(screen.getByText("Billing period audit")).toBeTruthy();
  });
});

describe("list row dates", () => {
  it("shows the period and the created date so equal counts differ", () => {
    const base = { findings: 2, open: 2, noted: 0, period: { kind: "week" as const, start: "2026-11-02", end: "2026-11-08" } };
    render(
      <AuditList
        audits={[
          { ...base, id: 1, created_at: new Date(2026, 10, 9, 8, 5).toISOString() },
          { ...base, id: 2, created_at: new Date(2026, 10, 16, 17, 30).toISOString() },
        ]}
      />,
    );
    expect(screen.getByText("Created Mon 9 Nov 08:05")).toBeTruthy();
    expect(screen.getByText("Created Mon 16 Nov 17:30")).toBeTruthy();
  });
});

describe("approve and apply", () => {
  const split: Step = { kind: "split", block: { ref: "id", id: 4 }, first_minutes: 30 };
  const withSteps = (id: number, over: Partial<Finding> = {}) => finding({ id, title: `F${id}`, steps: [split], ...over });
  const box = (id: number) => screen.queryByRole("checkbox", { name: `Approve F${id}` }) as HTMLInputElement | null;
  const applyBtn = () => screen.getByRole("button", { name: /^Apply/ }) as HTMLButtonElement;
  const confirm = () => {
    fireEvent.click(applyBtn());
    fireEvent.click(screen.getByRole("button", { name: /^Apply \d+ fix(es)?$/ }));
  };

  it("ticks every open finding with steps by default, and gives none to findings without steps", () => {
    render(<AuditRun audit={audit([withSteps(1), finding({ id: 2, title: "F2" })])} />);
    expect(box(1)?.checked).toBe(true); // catches default-unticked
    expect(box(2)).toBeNull(); // catches a box on a finding with nothing to apply
  });

  it("gives no box to applied, failed or stale findings (FR-18)", () => {
    render(
      <AuditRun
        audit={audit([withSteps(1, { status: "applied" }), withSteps(2, { status: "failed" }), withSteps(3, { status: "stale" })])}
      />,
    );
    for (const id of [1, 2, 3]) expect(box(id)).toBeNull();
  });

  it("shows noted findings as handled in chat with no box; an empty note is not a note (FR-07)", () => {
    render(<AuditRun audit={audit([withSteps(1, { note: "Spurðu Jón" }), withSteps(2, { note: "" })])} />);
    expect(box(1)).toBeNull();
    expect(screen.getAllByText("Has a note — handled in chat")).toHaveLength(1); // catches "" counted as noted
    expect(box(2)).not.toBeNull();
  });

  it("brings the box back when the note is cleared on the page, and removes it when a note is added", async () => {
    saveAuditNote.mockImplementation(async () => ({ ok: true, data: {} as Finding }));
    render(<AuditRun audit={audit([withSteps(1, { note: "old" }), withSteps(2)])} />);
    const first = screen.getAllByRole("button", { name: "Edit note" })[0];
    fireEvent.click(first);
    const area = screen.getByLabelText("Note");
    fireEvent.change(area, { target: { value: "" } });
    fireEvent.blur(area);
    await waitFor(() => expect(box(1)).not.toBeNull()); // catches note state kept only in the box
    fireEvent.click(screen.getAllByRole("button", { name: "Add note" })[1]);
    const area2 = screen.getByLabelText("Note");
    fireEvent.change(area2, { target: { value: "bíða" } });
    fireEvent.blur(area2);
    await waitFor(() => expect(box(2)).toBeNull());
  });

  it("sends only the ticked findings (opt-out), by id", async () => {
    applyAudit.mockResolvedValue({ ok: true, data: audit([]) });
    render(<AuditRun audit={audit([withSteps(1), withSteps(2), withSteps(3)])} />);
    fireEvent.click(box(2) as HTMLInputElement);
    confirm();
    await waitFor(() => expect(applyAudit).toHaveBeenCalledTimes(1));
    expect(applyAudit).toHaveBeenCalledWith(7, [
      { finding_id: 1, scale_tickets: [] },
      { finding_id: 3, scale_tickets: [] },
    ]); // catches sending unticked, noted or non-open findings
  });

  it("never sends a noted finding", async () => {
    applyAudit.mockResolvedValue({ ok: true, data: audit([]) });
    render(<AuditRun audit={audit([withSteps(1, { note: "x" }), withSteps(2)])} />);
    confirm();
    await waitFor(() => expect(applyAudit).toHaveBeenCalled());
    expect((applyAudit.mock.calls[0][1] as ApplyItem[]).map((i) => i.finding_id)).toEqual([2]);
  });

  it("calls once on a double click and disables Apply while it runs", async () => {
    let finish: (v: Applied) => void = () => {};
    applyAudit.mockImplementation(() => new Promise<Applied>((r) => (finish = r)));
    render(<AuditRun audit={audit([withSteps(1)])} />);
    fireEvent.click(applyBtn());
    const go = screen.getByRole("button", { name: /^Apply \d+ fix(es)?$/ });
    fireEvent.click(go);
    fireEvent.click(go);
    expect(applyAudit).toHaveBeenCalledTimes(1); // catches no in-flight guard
    expect((screen.getByRole("button", { name: "Applying…" }) as HTMLButtonElement).disabled).toBe(true);
    await act(async () => finish({ ok: true, data: audit([withSteps(1, { status: "applied" })]) }));
  });

  it("disables Apply when every box is unticked", () => {
    render(<AuditRun audit={audit([withSteps(1)])} />);
    fireEvent.click(box(1) as HTMLInputElement);
    expect(applyBtn().disabled).toBe(true);
  });

  const scale: Step = { kind: "scale_day", day: "2026-11-02", candidates: ["A-1", "A-2", "A-3"] };
  const tick = (k: string) => screen.getByRole("checkbox", { name: `Give extra time to ${k}` }) as HTMLInputElement;

  it("lists scale candidates as boxes, none ticked, and sends the ticked keys", async () => {
    applyAudit.mockResolvedValue({ ok: true, data: audit([]) });
    render(<AuditRun audit={audit([finding({ id: 5, title: "F5", check: "day_not_8h", steps: [scale] })])} />);
    for (const k of ["A-1", "A-2", "A-3"]) expect(tick(k).checked).toBe(false); // catches default-all-ticked
    fireEvent.click(tick("A-3"));
    fireEvent.click(tick("A-1"));
    confirm();
    await waitFor(() => expect(applyAudit).toHaveBeenCalled());
    expect(applyAudit).toHaveBeenCalledWith(7, [{ finding_id: 5, scale_tickets: ["A-1", "A-3"] }]);
  });

  it("unticking a scale candidate removes it again", async () => {
    applyAudit.mockResolvedValue({ ok: true, data: audit([]) });
    render(<AuditRun audit={audit([finding({ id: 5, title: "F5", steps: [scale] })])} />);
    fireEvent.click(tick("A-1"));
    fireEvent.click(tick("A-2"));
    fireEvent.click(tick("A-2"));
    confirm();
    await waitFor(() => expect(applyAudit).toHaveBeenCalled());
    expect(applyAudit).toHaveBeenCalledWith(7, [{ finding_id: 5, scale_tickets: ["A-1"] }]);
  });

  it("asks for a ticket on a ticked scale finding with none picked, and neither counts nor sends it", () => {
    render(<AuditRun audit={audit([finding({ id: 5, title: "F5", steps: [scale] }), withSteps(1)])} />);
    expect(screen.getByText("Pick at least one ticket")).toBeTruthy();
    expect(applyBtn().textContent).toBe("Apply 1 of 2"); // catches counting the unpicked scale finding
    expect(screen.getByRole("button", { name: "1 needs a ticket" })).toBeTruthy();
    fireEvent.click(tick("A-1"));
    expect(screen.queryByText("Pick at least one ticket")).toBeNull();
    expect(applyBtn().textContent).toBe("Apply 2 approved");
    fireEvent.click(tick("A-1"));
    expect(applyBtn().textContent).toBe("Apply 1 of 2");
  });

  it("'needs a ticket' focuses the finding that needs one, which wears the amber rule until a pick", () => {
    render(<AuditRun audit={audit([withSteps(1), finding({ id: 5, title: "F5", steps: [scale] })])} />);
    const h = () => screen.getByRole("heading", { name: "F5" });
    expect(h().className).toContain("au-problem--pick");
    expect(screen.getByRole("heading", { name: "F1" }).className).not.toContain("au-problem--pick");
    fireEvent.click(screen.getByRole("button", { name: "1 needs a ticket" }));
    expect(document.activeElement?.id).toBe("au-f-5"); // catches focusing the first finding instead
    fireEvent.click(tick("A-1"));
    expect(h().className).not.toContain("au-problem--pick");
    expect(screen.queryByRole("button", { name: /needs a ticket/ })).toBeNull();
  });

  it("does not nag about tickets once the scale finding is opted out", () => {
    render(<AuditRun audit={audit([finding({ id: 5, title: "F5", steps: [scale] })])} />);
    fireEvent.click(box(5) as HTMLInputElement);
    expect(screen.queryByText("Pick at least one ticket")).toBeNull();
  });

  it("sends only the picked scale finding when another has none picked", async () => {
    applyAudit.mockResolvedValue({ ok: true, data: audit([]) });
    render(<AuditRun audit={audit([finding({ id: 5, title: "F5", steps: [scale] }), withSteps(1)])} />);
    confirm();
    await waitFor(() => expect(applyAudit).toHaveBeenCalled());
    expect(applyAudit).toHaveBeenCalledWith(7, [{ finding_id: 1, scale_tickets: [] }]);
  });

  it("shows the audit the daemon returns: applied results, failed error, stale", async () => {
    const result = { done: [], created_keys: ["GENAI-2301"], new_block_ids: [88, 89] };
    applyAudit.mockResolvedValue({
      ok: true,
      data: audit([
        withSteps(1, { status: "applied", result }),
        withSteps(2, { status: "failed", error: "Jira said no" }),
        withSteps(3, { status: "stale", error: "changed since audit, ask in chat" }),
      ]),
    });
    render(<AuditRun audit={audit([withSteps(1), withSteps(2), withSteps(3)])} />);
    confirm();
    expect(await screen.findByText("Applied")).toBeTruthy();
    expect(screen.getByText("Failed").className).toContain("au-chip--failed");
    expect(screen.getByText("Stale").className).toContain("au-chip--stale");
    expect(screen.getByText("Jira said no")).toBeTruthy();
    expect(screen.getByText(/Changed since the audit — ask in chat\./)).toBeTruthy();
    expect(document.querySelector(".au-result")?.textContent).toContain("New blocks 88, 89");
    expect(document.querySelector(".au-result")?.textContent).toContain("Created GENAI-2301");
    for (const id of [1, 2, 3]) expect(box(id)).toBeNull();
  });

  it("shows no result line for an applied finding that produced nothing new", async () => {
    applyAudit.mockResolvedValue({
      ok: true,
      data: audit([withSteps(1, { status: "applied", result: { done: [], created_keys: [], new_block_ids: [] } })]),
    });
    render(<AuditRun audit={audit([withSteps(1)])} />);
    confirm();
    await screen.findByText("Applied");
    expect(document.querySelector(".au-result")).toBeNull();
  });

  it("shows the apply error and keeps the page as it was (catches swallowed error)", async () => {
    applyAudit.mockResolvedValue({ ok: false, error: "audit 7 is already being applied" });
    render(<AuditRun audit={audit([withSteps(1)])} />);
    confirm();
    expect((await screen.findByRole("alert")).textContent).toContain("audit 7 is already being applied");
    expect(screen.getByText("Open")).toBeTruthy();
    expect(box(1)?.checked).toBe(true);
    expect(applyBtn().disabled).toBe(false); // can retry
  });

  it("counts the approved findings live in the button label", () => {
    render(<AuditRun audit={audit([withSteps(1), withSteps(2), withSteps(3, { note: "x" })])} />);
    expect(applyBtn().textContent).toBe("Apply 2 approved"); // catches counting noted or all findings
    fireEvent.click(box(1) as HTMLInputElement);
    expect(applyBtn().textContent).toBe("Apply 1 approved");
  });

  it("says why Apply is disabled when nothing is ticked, and drops the reason when something is", () => {
    render(<AuditRun audit={audit([withSteps(1)])} />);
    expect(screen.queryByText("Tick at least one finding")).toBeNull();
    fireEvent.click(box(1) as HTMLInputElement);
    expect(screen.getByText("Tick at least one finding")).toBeTruthy();
    expect(applyBtn().getAttribute("title")).toBe("Tick at least one finding");
    expect(applyBtn().textContent).toBe("Apply 0 approved");
  });

  it("shows Applying… while the request runs, with no ticking reason", async () => {
    let finish: (v: Applied) => void = () => {};
    applyAudit.mockImplementation(() => new Promise<Applied>((r) => (finish = r)));
    render(<AuditRun audit={audit([withSteps(1)])} />);
    confirm();
    expect(screen.getByRole("button", { name: "Applying…" })).toBeTruthy();
    expect(screen.queryByText("Tick at least one finding")).toBeNull();
    expect(document.querySelector(".au-outcome")?.getAttribute("aria-live")).toBe("polite");
    expect(document.querySelector(".au-apply")?.getAttribute("aria-live")).toBeNull(); // not the whole bar
    await act(async () => finish({ ok: true, data: audit([withSteps(1, { status: "applied" })]) }));
  });

  it("puts an icon on the handled line and on the applied result", async () => {
    render(<AuditRun audit={audit([withSteps(1, { note: "x" })])} />);
    expect(document.querySelector(".au-handled svg")).toBeTruthy();
    cleanup();
    render(
      <AuditRun
        audit={audit([withSteps(1, { status: "applied", result: { done: [], created_keys: ["A-9"], new_block_ids: [] } })])}
      />,
    );
    expect(document.querySelector(".au-result svg")).toBeTruthy();
  });

  const at = (h: number, m: number) => new Date(2026, 10, 2, h, m).toISOString();
  const fpOf = (id: number, a: [number, number], b: [number, number]) => ({
    block_id: id,
    started_at: at(...a),
    ended_at: at(...b),
    jira_issue: null,
  });
  const lines = () => [...document.querySelectorAll(".au-result li")].map((l) => l.textContent);
  const applied = (steps: Step[], expectFp: ReturnType<typeof fpOf>[], result: Partial<Finding["result"] & object>) =>
    withSteps(1, {
      status: "applied",
      steps,
      expect: expectFp,
      result: { done: steps.map(() => "raw"), created_keys: [], new_block_ids: [], ...result },
    });

  it("words a move from the step and the block time, not the daemon text", () => {
    const steps: Step[] = [{ kind: "assign", block: { ref: "id", id: 1 }, ticket: { ref: "key", key: "GENAI-2265" } }];
    render(<AuditRun audit={audit([applied(steps, [fpOf(1, [9, 0], [11, 0])], {})])} />);
    expect(lines()).toEqual(["Moved 09:00–11:00 to GENAI-2265"]);
  });

  it("words a split with both halves and does not repeat the new block", () => {
    const steps: Step[] = [{ kind: "split", block: { ref: "id", id: 2 }, first_minutes: 60 }];
    render(<AuditRun audit={audit([applied(steps, [fpOf(2, [11, 0], [13, 0])], { new_block_ids: [9] })])} />);
    expect(lines()).toEqual(["Split 11:00–13:00 into 11:00–12:00 and 12:00–13:00"]); // catches a duplicate "New block 9"
  });

  it("still lists new blocks when no split step explains them", () => {
    const steps: Step[] = [{ kind: "assign", block: { ref: "id", id: 1 }, ticket: null }];
    render(<AuditRun audit={audit([applied(steps, [fpOf(1, [9, 0], [10, 0])], { new_block_ids: [9, 10] })])} />);
    expect(lines()).toEqual(["Took 09:00–10:00 off its ticket", "New blocks 9, 10"]);
  });

  it("words a created ticket from created_keys, once", () => {
    const steps: Step[] = [{ kind: "create_ticket", summary: "S", description: "", account_id: "5" }];
    render(<AuditRun audit={audit([applied(steps, [], { created_keys: ["GENAI-2301"] })])} />);
    expect(lines()).toEqual(["Created GENAI-2301"]);
  });

  it("falls back to the daemon text when a step can't be worded", () => {
    const steps: Step[] = [{ kind: "scale_day", day: "2026-11-19", candidates: ["A-1"] }];
    render(<AuditRun audit={audit([applied(steps, [], { done: ["scaled something"] })])} />);
    expect(lines()).toEqual(["scaled something"]); // no ticks known on a fresh page load
  });

  const scaleApplied = async (ticks: string[], candidates: string[]) => {
    const steps: Step[] = [{ kind: "scale_day", day: "2026-11-19", candidates }];
    applyAudit.mockResolvedValue({ ok: true, data: audit([applied(steps, [], {})]) });
    render(<AuditRun audit={audit([finding({ id: 1, title: "F1", steps })])} />);
    for (const k of ticks) fireEvent.click(tick(k));
    confirm();
    await screen.findByText("Applied");
  };

  it("words a scale with the ticked tickets: two joined with and", async () => {
    await scaleApplied(["GENAI-2205", "GENAI-2253"], ["GENAI-2205", "GENAI-2253", "GENAI-9"]);
    expect(lines()).toEqual(["Scaled Thu 19 Nov to 8 h across GENAI-2205 and GENAI-2253"]);
  });

  it("words a scale with one ticket and with three", async () => {
    await scaleApplied(["A-1"], ["A-1", "A-2"]);
    expect(lines()).toEqual(["Scaled Thu 19 Nov to 8 h across A-1"]);
    cleanup();
    await scaleApplied(["A-1", "A-2", "A-3"], ["A-1", "A-2", "A-3"]);
    expect(lines()).toEqual(["Scaled Thu 19 Nov to 8 h across A-1, A-2 and A-3"]);
  });

  it("keeps the done lines of a failed finding next to its error", () => {
    const steps: Step[] = [{ kind: "assign", block: { ref: "id", id: 1 }, ticket: { ref: "key", key: "A-1" } }];
    const f = applied(steps, [fpOf(1, [9, 0], [10, 0])], {});
    render(<AuditRun audit={audit([{ ...f, status: "failed", error: "Jira said no" }])} />);
    expect(document.querySelector(".au-result--kept li")?.textContent).toBe("Moved 09:00–10:00 to A-1");
    expect(screen.getByText("Jira said no")).toBeTruthy();
  });

  it("shows one outcome line after applying, counting only what was sent", async () => {
    applyAudit.mockResolvedValue({
      ok: true,
      data: audit([
        withSteps(1, { status: "applied" }),
        withSteps(2, { status: "applied" }),
        withSteps(3, { status: "failed", error: "x" }),
        withSteps(4, { status: "stale" }),
        withSteps(5, { status: "applied" }), // not sent: noted
      ]),
    });
    render(<AuditRun audit={audit([withSteps(1), withSteps(2), withSteps(3), withSteps(4), withSteps(5, { note: "n" })])} />);
    confirm();
    await waitFor(() => expect(document.querySelector(".au-outcome")?.textContent).toBe("2 applied · 1 failed · 1 stale"));
  });

  it("focuses the first sent finding after applying", async () => {
    applyAudit.mockResolvedValue({
      ok: true,
      data: audit([withSteps(1, { day: "2026-11-04", status: "applied" }), withSteps(2, { day: "2026-11-02", status: "applied" })]),
    });
    render(<AuditRun audit={audit([withSteps(1, { day: "2026-11-04" }), withSteps(2, { day: "2026-11-02" })])} />);
    confirm();
    await waitFor(() => expect(document.activeElement?.id).toBe("au-f-2")); // earliest day, not first in storage order
  });

  it("refreshes the header counts from the returned audit", async () => {
    applyAudit.mockResolvedValue({ ok: true, data: audit([withSteps(1, { status: "applied" }), withSteps(2)]) });
    render(<AuditRun audit={audit([withSteps(1), withSteps(2)])} />);
    expect(document.querySelector(".au-counts")?.textContent).toBe("2 findings · 2 open · 0 noted");
    confirm();
    await waitFor(() => expect(document.querySelector(".au-counts")?.textContent).toBe("2 findings · 1 open · 0 noted"));
  });

  it("counts a note saved on the page in the header", async () => {
    saveAuditNote.mockResolvedValue({ ok: true, data: {} as Finding });
    render(<AuditRun audit={audit([withSteps(1)])} />);
    fireEvent.click(screen.getByRole("button", { name: "Add note" }));
    const area = screen.getByLabelText("Note");
    fireEvent.change(area, { target: { value: "x" } });
    fireEvent.blur(area);
    await waitFor(() => expect(document.querySelector(".au-counts")?.textContent).toBe("1 finding · 1 open · 1 noted"));
  });

  it("shows the ticket title beside the key when the evidence carries one", () => {
    render(
      <AuditRun
        audit={audit([finding({ id: 5, evidence: ["A-1: Þýðing á vef"], steps: [{ kind: "scale_day", day: "2026-11-02", candidates: ["A-1", "A-2"] }] })])}
      />,
    );
    expect(screen.getByText("Þýðing á vef")).toBeTruthy();
    expect(document.querySelectorAll(".au-scale-title")).toHaveLength(1); // none invented for A-2
  });

  it("explains a stale finding and does not echo the raw reason", () => {
    render(<AuditRun audit={audit([withSteps(1, { status: "stale", error: "changed since audit, ask in chat" })])} />);
    expect(screen.getByText(/Changed since the audit — ask in chat\. The blocks were edited/)).toBeTruthy();
    expect(screen.queryByText("changed since audit, ask in chat")).toBeNull();
  });

  it("says Nothing left to apply and hides the button once no open finding can be applied", () => {
    render(<AuditRun audit={audit([withSteps(1, { status: "applied" }), withSteps(2, { status: "stale" })])} />);
    expect(screen.getByText("Nothing left to apply")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Apply/ })).toBeNull();
    expect(screen.queryByText("Tick at least one finding")).toBeNull();
  });

  it("shows only the outcome line after a successful apply: no button, no reason, no Nothing left", async () => {
    applyAudit.mockResolvedValue({ ok: true, data: audit([withSteps(1, { status: "applied" }), withSteps(2)]) });
    render(<AuditRun audit={audit([withSteps(1), withSteps(2)])} />);
    fireEvent.click(box(2) as HTMLInputElement);
    confirm();
    await waitFor(() => expect(document.querySelector(".au-outcome")?.textContent).toBe("1 applied · 0 failed · 0 stale"));
    expect(screen.queryByRole("button", { name: /^Apply/ })).toBeNull(); // catches a bar that stays open for a second apply
    expect(screen.queryByText("Tick at least one finding")).toBeNull();
    expect(screen.queryByText("Nothing left to apply")).toBeNull();
  });

  it("asks to confirm with one fix sentence per finding before anything is sent, and Cancel sends nothing", () => {
    render(<AuditRun audit={audit([withSteps(1), withSteps(2)])} />);
    fireEvent.click(applyBtn());
    expect([...document.querySelectorAll(".au-confirm-list li")].map((l) => l.textContent)).toEqual([
      "Split block 4 after 30 min",
      "Split block 4 after 30 min",
    ]); // a one-step finding is a plain line, no sub-list
    expect(screen.getByRole("button", { name: "Apply 2 fixes" })).toBeTruthy();
    expect(screen.getByText("This can’t be undone from the page.")).toBeTruthy();
    expect(applyAudit).not.toHaveBeenCalled(); // catches applying on the first click
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(applyBtn().textContent).toBe("Apply 2 approved");
    expect(applyAudit).not.toHaveBeenCalled();
  });

  it("says fix in the singular for one finding", () => {
    render(<AuditRun audit={audit([withSteps(1)])} />);
    fireEvent.click(applyBtn());
    expect(screen.getByRole("list", { name: "Apply 1 fix" })).toBeTruthy();
  });

  it("moves focus to Confirm when it opens, and Escape cancels without sending", () => {
    render(<AuditRun audit={audit([withSteps(1)])} />);
    fireEvent.click(applyBtn());
    expect(document.activeElement).toBe(screen.getByRole("button", { name: /^Apply \d+ fix(es)?$/ })); // catches focus left on the vanished Apply button
    fireEvent.keyDown(screen.getByRole("button", { name: /^Apply \d+ fix(es)?$/ }), { key: "Escape" });
    expect(screen.queryByRole("button", { name: /^Apply \d+ fix(es)?$/ })).toBeNull();
    expect(applyBtn().textContent).toBe("Apply 1 approved");
    expect(document.activeElement).toBe(applyBtn()); // catches focus lost to <body> when the panel unmounts
    expect(applyAudit).not.toHaveBeenCalled();
  });

  it("returns focus to Apply after Cancel and after an apply error", async () => {
    applyAudit.mockResolvedValue({ ok: false, error: "boom" });
    render(<AuditRun audit={audit([withSteps(1)])} />);
    fireEvent.click(applyBtn());
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(document.activeElement).toBe(applyBtn());
    confirm();
    await screen.findByRole("alert");
    expect(document.activeElement).toBe(applyBtn());
  });

  it("words a scale in the confirm with only the picked tickets, one sub-line per step", () => {
    const steps: Step[] = [
      { kind: "assign", block: { ref: "id", id: 4 }, ticket: { ref: "key", key: "A-9" } },
      { kind: "scale_day", day: "2026-11-16", candidates: ["A-1", "A-2"] },
    ];
    render(<AuditRun audit={audit([finding({ id: 5, title: "F5", steps })])} />);
    fireEvent.click(tick("A-1"));
    fireEvent.click(applyBtn());
    const subs = [...document.querySelectorAll(".au-confirm-list li li")].map((l) => l.textContent);
    expect(subs).toEqual(["Move block 4 to A-9", "Scale Mon 16 Nov to 8 h across A-1"]); // one line per step; A-2 not picked
    expect(screen.getByRole("button", { name: "Apply 1 fix" })).toBeTruthy();
  });

  it("says 'need' for two findings without a ticket", () => {
    const s2: Step = { kind: "scale_day", day: "2026-11-02", candidates: ["A-1"] };
    render(<AuditRun audit={audit([finding({ id: 5, title: "F5", steps: [s2] }), finding({ id: 6, title: "F6", steps: [s2] })])} />);
    expect(screen.getByRole("button", { name: "Apply 0 of 2" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "2 need a ticket" })).toBeTruthy();
  });

  it("offers Retry on an apply error that re-sends the same findings", async () => {
    applyAudit.mockResolvedValueOnce({ ok: false, error: "boom" });
    applyAudit.mockResolvedValueOnce({ ok: true, data: audit([withSteps(1, { status: "applied" })]) });
    render(<AuditRun audit={audit([withSteps(1)])} />);
    confirm();
    await screen.findByRole("alert");
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(applyAudit).toHaveBeenCalledTimes(2));
    expect(applyAudit.mock.calls[1][1]).toEqual(applyAudit.mock.calls[0][1]);
  });

  it("marks an unticked finding 'Skipped — not approved' after the apply, not a finding that was applied", async () => {
    applyAudit.mockResolvedValue({ ok: true, data: audit([withSteps(1, { status: "applied" }), withSteps(2)]) });
    render(<AuditRun audit={audit([withSteps(1), withSteps(2)])} />);
    fireEvent.click(box(2) as HTMLInputElement);
    expect(screen.queryByText("Skipped — not approved")).toBeNull(); // catches showing it before the apply
    confirm();
    await screen.findByText("Skipped — not approved");
    expect(screen.getAllByText("Skipped — not approved")).toHaveLength(1);
  });

  it("folds an applied card: no Fix list, no note button, Evidence and Result stay", () => {
    const steps: Step[] = [{ kind: "describe", block: { ref: "id", id: 1 }, description: "x" }];
    render(<AuditRun audit={audit([applied(steps, [], { done: ["d"] })])} />);
    expect(screen.queryByText("Fix")).toBeNull();
    expect(screen.queryByRole("button", { name: /note/i })).toBeNull();
    expect(screen.getByText("Evidence")).toBeTruthy();
    expect(document.querySelector(".au-result")).toBeTruthy();
  });

  it("keeps the Fix list and note button on failed and stale cards", () => {
    render(<AuditRun audit={audit([withSteps(1, { status: "failed", error: "x" }), withSteps(2, { status: "stale" })])} />);
    expect(screen.getAllByText("Fix")).toHaveLength(2);
    expect(screen.getAllByRole("button", { name: "Add note" })).toHaveLength(2);
  });

  it("puts the problem sentence first in the card, before the check and status", () => {
    render(<AuditRun audit={audit([withSteps(1, { title: "Ticket is wrong for this block" })])} />);
    const first = document.querySelector(".au-finding")?.firstElementChild as HTMLElement;
    expect(first.tagName).toBe("H3");
    expect(first.textContent).toBe("Ticket is wrong for this block");
    expect(first.className).toBe("au-problem");
  });

  it("Escape in the note reverts to the saved text and closes without saving", () => {
    render(<AuditRun audit={audit([finding({ id: 4, note: "saved" })])} />);
    const area = openNote("Edit note");
    fireEvent.change(area, { target: { value: "typed" } });
    fireEvent.keyDown(area, { key: "Escape" });
    expect(screen.queryByLabelText("Note")).toBeNull();
    fireEvent.blur(area);
    expect(saveAuditNote).not.toHaveBeenCalled(); // catches saving the typed text on the blur Escape causes
    expect(screen.getByText("saved")).toBeTruthy(); // catches keeping the typed text
    expect(screen.queryByText("typed")).toBeNull();
    expect((openNote("Edit note")).value).toBe("saved");
  });

  it("labels the scale candidates", () => {
    render(<AuditRun audit={audit([finding({ id: 5, title: "F5", steps: [{ kind: "scale_day", day: "2026-11-02", candidates: ["A-1"] }] })])} />);
    expect(screen.getByText("Give the extra time to:").tagName).toBe("LEGEND");
  });

  it("says an open finding without steps has no automatic fix", () => {
    render(<AuditRun audit={audit([finding({ id: 2, title: "F2" })])} />);
    expect(screen.getByText("No automatic fix — info only")).toBeTruthy();
  });

  it("does not claim a fix is missing on an applied finding without steps", () => {
    render(<AuditRun audit={audit([finding({ id: 2, status: "applied" })])} />);
    expect(screen.queryByText("No automatic fix — info only")).toBeNull();
  });
});
