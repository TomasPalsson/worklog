// Finding detail: block rows, before → after, marks, open-day link, and the page's fetches.
// Mocks only the server-action and daemon-transport boundaries.

import { afterEach, beforeEach, describe, expect, it, mock } from "bun:test";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { Audit, BlockRef, Finding, Step } from "@/lib/audit_contract";
import type { Block, TicketDetail } from "@/lib/types";

mock.module("@/app/actions-audit", () => ({ saveAuditNote: mock(async () => ({ ok: false, error: "x" })), applyAudit: mock(async () => ({ ok: false, error: "x" })) }));
const callImpl = mock(async (_m: string, _p: string, _b?: unknown): Promise<unknown> => ({}));
const realDaemon = { ...(await import("@/lib/daemon")) };
mock.module("@/lib/daemon", () => ({ ...realDaemon, call: (m: string, p: string, b?: unknown) => callImpl(m, p, b) }));
const { AuditRun } = await import("./AuditRun");
const { marksFor } = await import("@/lib/auditDetails");
const { loadAuditDetails } = await import("@/lib/daemonAudit");
const { default: AuditRunPage } = await import("@/app/audit/[id]/page");

afterEach(cleanup);
beforeEach(() => callImpl.mockReset());

const block = (over: Partial<Block> = {}): Block => ({
  id: 5,
  day: "2026-11-02",
  jira_issue: "ABC-1",
  started_at: "2026-11-02T09:00:00",
  ended_at: "2026-11-02T10:00:00",
  duration_seconds: 3600,
  description: "fix login",
  estimated_by: "claude",
  tempo_worklog_id: null,
  is_personal: false,
  ignored_at: null,
  dirty: false,
  event_count: 8,
  sources: [{ source: "claude_prompt", n: 5 }, { source: "git_commit", n: 3 }],
  project_path: "/Users/x/Desktop/Work/acme",
  project: "acme",
  confidence: "high",
  ...over,
});

const ticket = (over: Partial<TicketDetail> = {}): TicketDetail =>
  ({ key: "ABC-1", summary: "Login fixes", status: "In Progress", status_category: "indeterminate", updated: "2026-11-02T08:00:00Z", ...over }) as TicketDetail;

const finding = (steps: Step[], over: Partial<Finding> = {}): Finding => ({
  id: 1,
  audit_id: 7,
  day: "2026-11-02",
  check: "wrong_ticket",
  title: "Wrong ticket",
  evidence: [],
  steps,
  expect: [{ block_id: 5, started_at: "2026-11-02T09:00:00", ended_at: "2026-11-02T10:00:00", jira_issue: "ABC-1" }],
  note: null,
  status: "open",
  result: null,
  error: null,
  ...over,
});

const audit = (findings: Finding[]): Audit => ({
  id: 7,
  created_at: "2026-11-09T08:00:00Z",
  period: { kind: "day", start: "2026-11-02", end: "2026-11-02" },
  summary: [],
  findings,
});

const on = (id: number): BlockRef => ({ ref: "id", id });
const details = (blocks: Block[] = [block()], tickets: TicketDetail[] = [ticket()]) => ({
  blocks: Object.fromEntries(blocks.map((b) => [b.id, b])),
  tickets: Object.fromEntries(tickets.map((t) => [t.key, t])),
  lineTexts: {} as Record<string, string | null>,
});
const show = (f: Finding, d: ReturnType<typeof details> | null = details()) => render(<AuditRun audit={audit([f])} details={d} />);
const table = (name: "Before" | "After") =>
  [...document.querySelectorAll("table")].find((t) => t.querySelector("caption")?.textContent === name) as HTMLTableElement | undefined;
const rowsOf = (name: "Before" | "After") => [...(table(name)?.querySelectorAll("tbody tr") ?? [])].map((tr) => [...tr.querySelectorAll("td")] as HTMLElement[]);
const [TIME, LEN, TICKET, TEXT] = [0, 1, 2, 3];
const sr = (td: HTMLElement) => td.querySelector(".sr-only")?.textContent;

describe("Before / After table (FR-21..25)", () => {
  it("is a real table per side: sr-only caption, column headers with scope, Time Length Ticket Text", () => {
    show(finding([{ kind: "describe", block: on(5), description: "x" }]));
    for (const name of ["Before", "After"] as const) {
      expect(table(name)?.querySelector("caption")?.className).toBe("sr-only");
      const ths = [...(table(name)?.querySelectorAll("th") ?? [])];
      expect(ths.map((t) => t.textContent)).toEqual(["Time", "Length", "Ticket", "Text"]);
      expect(ths.every((t) => t.getAttribute("scope") === "col")).toBe(true);
    }
  });

  it("Before has one row per block: time, length, ticket key with its title, text", () => {
    show(finding([]));
    const [row] = rowsOf("Before");
    expect(rowsOf("Before")).toHaveLength(1);
    expect(row[TIME].textContent).toMatch(/^\d\d:\d\d–\d\d:\d\d$/);
    expect(row[LEN].textContent).toBe("1h");
    expect(row[TICKET].querySelector(".au-key")?.textContent).toBe("ABC-1");
    expect(row[TICKET].querySelector(".au-tt")?.getAttribute("title")).toBe("Login fixes"); // full title kept for the truncated cell
    expect(row[TEXT].textContent).toBe("fix login");
  });

  it("lists every block the finding touches, from expect and from steps", () => {
    show(finding([{ kind: "describe", block: on(6), description: "x" }]), details([block(), block({ id: 6, description: "other" })]));
    expect(rowsOf("Before")).toHaveLength(2); // catches listing only expect or only steps
  });

  it("says No ticket, shows the key alone when the ticket fetch failed, keeps Icelandic as typed", () => {
    show(finding([], { expect: [{ block_id: 5, started_at: "2026-11-02T09:00:00", ended_at: "2026-11-02T10:00:00", jira_issue: null }] }), details([block({ jira_issue: null })], []));
    expect(rowsOf("Before")[0][TICKET].textContent).toBe("No ticket");
    cleanup();
    show(finding([], { expect: [{ block_id: 5, started_at: "2026-11-02T09:00:00", ended_at: "2026-11-02T10:00:00", jira_issue: "ABC-1" }] }), details([block({ description: "Þýðing á vef — lagfæring" })], []));
    expect(rowsOf("Before")[0][TICKET].textContent).toBe("ABC-1");
    expect(rowsOf("Before")[0][TEXT].textContent).toBe("Þýðing á vef — lagfæring");
  });

  it("links the Before time to the block in the day view (FR-25)", () => {
    show(finding([]));
    expect(screen.getByRole("link", { name: /^Open \d\d:\d\d–\d\d:\d\d in the day view$/ }).getAttribute("href")).toBe("/2026-11-02/block/5");
  });

  it("highlights a changed After cell (class, 'changed: ' prefix), strikes the matching Before cell, leaves the rest muted", () => {
    show(finding([{ kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } }]), details([block()], [ticket(), ticket({ key: "ABC-2", summary: "Billing" })]));
    const [after] = rowsOf("After");
    const [before] = rowsOf("Before");
    expect(after[TICKET].className).toBe("au-chg");
    expect(sr(after[TICKET])).toBe("changed: "); // catches colour alone
    expect(after[TICKET].querySelector(".au-key")?.textContent).toBe("ABC-2");
    expect(before[TICKET].className).toBe("au-old");
    for (const i of [TIME, LEN, TEXT]) {
      expect(after[i].className).toBe("au-same");
      expect(before[i].className).toBe("au-same");
      expect(sr(after[i])).toBeUndefined(); // catches marking unchanged cells
    }
  });

  it("shows No ticket in After for a removed ticket", () => {
    show(finding([{ kind: "assign", block: on(5), ticket: null }]));
    expect(rowsOf("After")[0][TICKET].textContent).toBe("changed: No ticket");
  });

  it("splits into two After rows: both new lengths, the second marked + and new, ticket and text unchanged", () => {
    show(finding([{ kind: "split", block: on(5), first_minutes: 20 }]));
    const rows = rowsOf("After");
    expect(rows).toHaveLength(2);
    expect(rows.map((r) => r[LEN].textContent)).toEqual(["changed: 20m", "changed: 40m"]);
    expect(rows[1][TIME].querySelector(".au-plus")?.textContent).toBe("+");
    expect(rows[1][TIME].querySelector(".sr-only")?.textContent).toBe("new row: ");
    expect(rows[1][0].parentElement?.className).toBe("au-added");
    expect(rows[0][TIME].querySelector(".au-plus")).toBeNull(); // catches a + on the original half
    expect(rows[1][TICKET].className).toBe("au-same");
    expect(rowsOf("Before")).toHaveLength(1);
    expect(rowsOf("Before")[0][LEN].className).toBe("au-old");
  });

  it("applies a later step to a split half", () => {
    show(finding([{ kind: "split", block: on(5), first_minutes: 20 }, { kind: "assign", block: { ref: "split_tail", step: 0 }, ticket: { ref: "key", key: "ABC-2" } }]));
    const rows = rowsOf("After");
    expect(rows[1][TICKET].className).toBe("au-chg");
    expect(rows[0][TICKET].className).toBe("au-same"); // catches assigning to the head
  });

  it("shows new text, new length and a Personal tag", () => {
    show(
      finding([
        { kind: "describe", block: on(5), description: "Lagfæring á innskráningu" },
        { kind: "duration", block: on(5), minutes: 90 },
        { kind: "personal", block: on(5), is_personal: true },
      ]),
    );
    const [after] = rowsOf("After");
    expect(after[TEXT].textContent).toBe("changed: Lagfæring á innskráningu");
    expect(after[LEN].textContent).toBe("changed: 1h 30m");
    expect(after[TICKET].querySelector(".au-tag")?.textContent).toBe("Personal");
    expect(after[TICKET].className).toBe("au-chg");
    expect(rowsOf("Before")[0][TEXT].className).toBe("au-old");
    expect(rowsOf("Before")[0][TICKET].querySelector(".au-tag")).toBeNull();
  });

  it("chains two assigns: Before keeps the recorded ticket, After the last one", () => {
    show(finding([{ kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } }, { kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-3" } }]));
    expect(rowsOf("After")).toHaveLength(1);
    expect(rowsOf("After")[0][TICKET].querySelector(".au-key")?.textContent).toBe("ABC-3");
    expect(rowsOf("Before")[0][TICKET].querySelector(".au-key")?.textContent).toBe("ABC-1");
  });

  it("marks nothing on a block the steps do not touch", () => {
    show(finding([{ kind: "describe", block: on(6), description: "x" }]), details([block(), block({ id: 6 })]));
    expect(rowsOf("After")).toHaveLength(2);
    expect([...rowsOf("After")[0]].every((td) => td.className === "au-same")).toBe(true);
    expect(rowsOf("After")[1][TEXT].className).toBe("au-chg");
  });

  it("has only a Before table for a finding with no fix", () => {
    show(finding([]));
    expect(table("After")).toBeUndefined();
  });

  it("applied uses the same table: no disclosure button, old ticket from the fingerprint, new one marked", () => {
    const f = finding([{ kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } }], { status: "applied" });
    show(f, details([block({ jira_issue: "ABC-2" })], [ticket({ key: "ABC-2", summary: "Billing" }), ticket()]));
    expect(screen.queryByRole("button", { name: /what changed/ })).toBeNull();
    expect(rowsOf("Before")[0][TICKET].querySelector(".au-key")?.textContent).toBe("ABC-1"); // catches new → new
    expect(rowsOf("Before")[0][TICKET].className).toBe("au-old");
    expect(rowsOf("After")[0][TICKET].textContent).toContain("ABC-2");
    expect(rowsOf("After")[0][TICKET].className).toBe("au-chg");
  });

  it("never invents an old text: unknown shows a dash in Before", () => {
    show(finding([{ kind: "describe", block: on(5), description: "new text" }], { status: "applied" }));
    expect(rowsOf("Before")[0][TEXT].textContent).toBe("—");
    expect(rowsOf("After")[0][TEXT].textContent).toBe("changed: new text");
  });

  it("takes the old length from the fingerprint on a failed finding, and keeps the error line", () => {
    show(finding([{ kind: "split", block: on(5), first_minutes: 20 }], { status: "failed", error: "Jira said no" }), details([block({ duration_seconds: 1200 })]));
    expect(rowsOf("Before")[0][LEN].textContent).toBe("1h"); // fingerprint 09:00–10:00, not the live 20m
    expect(screen.getByText("Jira said no")).toBeTruthy();
  });

  it("lists the picked scale tickets as + extra rows, and no Before table without blocks", () => {
    const scale: Step = { kind: "scale_day", day: "2026-11-02", candidates: ["A-1", "A-2"] };
    render(<AuditRun audit={audit([finding([scale], { expect: [] })])} details={details([], [])} />);
    expect(table("After")).toBeUndefined(); // nothing picked yet
    fireEvent.click(screen.getByRole("checkbox", { name: "Give extra time to A-2" }));
    expect(rowsOf("After").map((r) => r[TICKET].textContent?.replace("changed: ", "") + "|" + r[LEN].textContent)).toEqual(["A-2|changed: + extra"]);
    expect(table("Before")).toBeUndefined();
  });

  it("puts the ticket title on its own line under the key, full title in title, in Before and After alike", () => {
    show(finding([{ kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } }]), details([block()], [ticket(), ticket({ key: "ABC-2", summary: "A very long billing title ".repeat(6) })]));
    for (const name of ["Before", "After"] as const) {
      const cell = rowsOf(name)[0][TICKET];
      expect(cell.querySelector(".au-tk .au-key")).toBeTruthy();
      expect(cell.querySelector(".au-tk .au-tt")).toBeNull(); // title is not on the key's line
      expect(cell.querySelector(".au-tt--sub")?.getAttribute("title")).toBe(name === "Before" ? "Login fixes" : "A very long billing title ".repeat(6));
    }
  });

  it("keeps the mark tags out of the struck Before ticket text", () => {
    show(finding([{ kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } }]), details([block()], [ticket({ summary: "Billing export" })]));
    const cell = rowsOf("Before")[0][TICKET];
    expect(cell.className).toBe("au-old");
    const tags = [...cell.querySelectorAll(".au-tag")];
    expect(tags.length).toBeGreaterThan(0);
    for (const t of tags) expect(t.closest(".au-key, .au-tt, .au-tn")).toBeNull(); // catches a tag inside the struck span
    expect(cell.querySelector(".au-key")).toBeTruthy(); // the struck parts still exist
  });

  it("keeps a ticket key in one nowrap span", () => {
    show(finding([]));
    expect(rowsOf("Before")[0][TICKET].querySelectorAll(".au-key")).toHaveLength(1);
  });
});

describe("line text step (FR-26)", () => {
  const LONG = "Lagaði innskráningu og uppfærði þýðingar fyrir greiðsluskjáinn og prófaði ferlið frá enda til enda með viðskiptavini";
  const lineText = (was: string | null, text: string): Step => ({ kind: "line_text", day: "2026-11-02", ticket: { ref: "key", key: "ABC-1" }, was, text });
  const lineFinding = (was: string | null, text: string) => finding([lineText(was, text)], { check: "short_text", expect: [] });
  const lineDetails = (current?: string | null) => ({ ...details([], [ticket()]), lineTexts: (current === undefined ? {} : { "2026-11-02|ABC-1": current }) as Record<string, string | null> });

  it("shows a ticket-line row in Before and After: key, was, new text, both in full", () => {
    show(lineFinding("stutt", LONG), lineDetails());
    const [before] = rowsOf("Before");
    const [after] = rowsOf("After");
    expect(before[TICKET].querySelector(".au-key")?.textContent).toBe("ABC-1");
    expect(before[TEXT].textContent).toBe("stutt");
    expect(after[TEXT].textContent).toBe(`changed: ${LONG}`); // catches a truncated or missing After text
    expect(after[TEXT].querySelector(".au-tt")).toBeNull(); // catches the 2-line clamp class
    expect(before[TEXT].className).toBe("au-old");
    expect(after[TEXT].className).toBe("au-chg");
    expect(after[TICKET].className).toBe("au-same"); // only the text changes
  });

  it("shows a muted 'generated text' when there was no text, and when the new text is blank", () => {
    const { unmount } = show(lineFinding(null, "Nýr texti"), lineDetails());
    expect(rowsOf("Before")[0][TEXT].textContent).toBe("generated text");
    expect(rowsOf("Before")[0][TEXT].querySelector(".au-tn")).not.toBeNull();
    unmount();
    show(lineFinding("gamall", "  "), lineDetails());
    expect(rowsOf("After")[0][TEXT].textContent).toBe("changed: generated text");
  });

  it("does not highlight when the new text equals the old", () => {
    // catches: always marking changed
    show(lineFinding("sami texti", "sami texti"), lineDetails());
    expect(rowsOf("Before")[0][TEXT].className).toBe("au-same");
    expect(rowsOf("After")[0][TEXT].className).toBe("au-same");
  });

  it("tags an open finding whose current text differs from was, and only then", () => {
    const { unmount } = show(lineFinding("gamall", "nýr"), lineDetails("annar texti"));
    expect(rowsOf("Before")[0][TEXT].textContent).toContain("changed since audit");
    unmount();
    // catches: comparing None with "" as different, and tagging when nothing was fetched
    for (const d of [lineDetails("gamall"), lineDetails(), null]) {
      const r = show(lineFinding("gamall", "nýr"), d);
      expect(rowsOf("Before")[0][TEXT].textContent).not.toContain("changed since audit");
      r.unmount();
    }
    const r = show(lineFinding(null, "nýr"), lineDetails(null));
    expect(rowsOf("Before")[0][TEXT].textContent).not.toContain("changed since audit");
    r.unmount();
    show(lineFinding(null, "nýr"), lineDetails("hand"));
    expect(rowsOf("Before")[0][TEXT].textContent).toContain("changed since audit");
  });

  it("does not tag a finding that is no longer open", () => {
    show({ ...lineFinding("gamall", "nýr"), status: "applied" }, lineDetails("nýr"));
    expect(rowsOf("Before")[0][TEXT].textContent).not.toContain("changed since audit");
  });
});

describe("line text fetches", () => {
  const f = (day: string) => finding([{ kind: "line_text", day, ticket: { ref: "key", key: "ABC-1" }, was: "x", text: "y" }], { expect: [], day });

  it("fetches each day's Tempo lines once and keeps only the text per ticket", async () => {
    callImpl.mockImplementation(async (_m, path) => {
      if (path === "/tempo/lines/2026-11-02") return [{ jira_issue: "ABC-1", text: "x", fallback_text: "zzz" }, { jira_issue: "ABC-2", text: null }];
      return ticket();
    });
    const d = await loadAuditDetails(audit([f("2026-11-02"), { ...f("2026-11-02"), id: 2 }]));
    const lines = callImpl.mock.calls.map((c) => c[1]).filter((p) => String(p).startsWith("/tempo/lines"));
    expect(lines).toEqual(["/tempo/lines/2026-11-02"]);
    expect(d.lineTexts).toEqual({ "2026-11-02|ABC-1": "x", "2026-11-02|ABC-2": null });
  });

  it("survives a failed lines fetch with no lineTexts for that day", async () => {
    callImpl.mockImplementation(async (_m, path) => {
      if (String(path).startsWith("/tempo/lines")) throw new realDaemon.DaemonError("boom", 500);
      return ticket();
    });
    const d = await loadAuditDetails(audit([f("2026-11-02")]));
    expect(d.lineTexts).toEqual({});
  });
});

describe("marks (FR-24)", () => {
  const b = block();
  it("marks a ticket Done before the block's day, not on or after it", () => {
    const done = (updated: string) => marksFor(b, ticket({ status_category: "done", updated }), "2026-11-02");
    expect(done("2026-11-01T23:59:00Z")).toContain("Ticket was Done before this day");
    expect(done("2026-11-02T00:01:00Z")).not.toContain("Ticket was Done before this day"); // catches <= instead of <
    expect(marksFor(b, ticket({ status_category: "indeterminate", updated: "2026-10-01T00:00:00Z" }), "2026-11-02")).not.toContain("Ticket was Done before this day");
  });

  it("does not mark a done ticket with no date", () => {
    expect(marksFor(b, ticket({ status_category: "done", updated: null }), "2026-11-02")).toEqual([]);
  });

  it("marks a title that shares no word with the block text or folder", () => {
    const no = "Ticket title shares no word with the block text or folder";
    expect(marksFor(b, ticket({ summary: "Billing export" }), "2026-11-02")).toContain(no);
    expect(marksFor(b, ticket({ summary: "LOGIN page" }), "2026-11-02")).not.toContain(no); // case-insensitive, text
    expect(marksFor(b, ticket({ summary: "Acme onboarding" }), "2026-11-02")).not.toContain(no); // folder counts
    expect(marksFor(block({ description: null, project: null, project_path: null }), ticket(), "2026-11-02")).toContain(no); // nothing to share
  });

  it("marks nothing without a ticket", () => {
    expect(marksFor(b, undefined, "2026-11-02")).toEqual([]);
  });
});

describe("Why disclosure and unavailable details", () => {
  it("is a native details, closed by default, holding evidence, folder, sources, Tempo state and type", () => {
    show(finding([], { evidence: ["ABC-1: fix"] }), details([block({ tempo_worklog_id: "" })]));
    const why = document.querySelector("details.au-why") as HTMLDetailsElement;
    expect(why.open).toBe(false);
    expect(why.querySelector("summary")?.textContent).toBe("Why");
    expect(screen.getByText("ABC-1: fix")).toBeTruthy();
    expect(screen.getByText("acme")).toBeTruthy();
    expect(screen.getByText("claude_prompt ×5, git_commit ×3")).toBeTruthy();
    expect(screen.getByText("Not synced to Tempo")).toBeTruthy(); // catches treating "" as synced
    expect(screen.getByText("Work")).toBeTruthy();
  });

  it("says Synced, Personal for those blocks, and Not synced for null", () => {
    show(finding([]), details([block({ tempo_worklog_id: "123", is_personal: true })]));
    expect(screen.getByText("Synced to Tempo")).toBeTruthy();
    expect(document.querySelector(".au-facts")?.textContent).toContain("Personal");
    expect(screen.getAllByText("Personal")).toHaveLength(2); // the Why line and the tag on the recorded row
    cleanup();
    show(finding([]), details([block({ tempo_worklog_id: null })]));
    expect(screen.getByText("Not synced to Tempo")).toBeTruthy();
  });

  it("shows the marks as tags in the Before ticket cell and as sentences in Why", () => {
    show(finding([]), details([block()], [ticket({ summary: "Billing export", status_category: "done", updated: "2026-10-01T00:00:00Z" })]));
    expect([...rowsOf("Before")[0][TICKET].querySelectorAll(".au-tag")].map((t) => t.textContent)).toEqual(["Done before", "No shared word"]);
    expect([...document.querySelectorAll(".au-why .au-mark")].map((m) => m.textContent)).toEqual(["Ticket was Done before this day", "Ticket title shares no word with the block text or folder"]);
  });

  it("keeps the fingerprint rows but says Block details unavailable when nothing was fetched", () => {
    show(finding([]), null);
    expect(screen.getByText("Block details unavailable")).toBeTruthy();
    expect(rowsOf("Before")[0][TEXT].textContent).toBe("—");
  });

  it("shows no rows, only the unavailable line, when there is neither fingerprint nor block", () => {
    show(finding([{ kind: "describe", block: on(6), description: "x" }], { expect: [] }), details([]));
    expect(screen.getByText("Block details unavailable")).toBeTruthy();
    expect(table("Before")).toBeUndefined();
  });

  it("shows nothing about blocks for a finding that touches none", () => {
    show(finding([], { expect: [] }));
    expect(screen.queryByText("Block details unavailable")).toBeNull();
    expect(document.querySelector("table")).toBeNull();
    expect(document.querySelector("details.au-why")).toBeNull(); // no evidence, no blocks
  });
});

describe("audit page fetches", () => {
  const page = async () => render(await AuditRunPage({ params: Promise.resolve({ id: "7" }) }));
  const paths = () => callImpl.mock.calls.map((c) => c[1]);

  it("fetches each day and each ticket once, current and proposed, then shows the rows", async () => {
    const f1 = finding([{ kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } }]);
    const f2 = finding([], { id: 2, expect: f1.expect });
    callImpl.mockImplementationOnce(async () => audit([f1, f2]));
    callImpl.mockImplementationOnce(async () => ({ blocks: [block()] }));
    callImpl.mockImplementationOnce(async () => ticket());
    callImpl.mockImplementationOnce(async () => ticket({ key: "ABC-2", summary: "Billing" }));
    await page();
    expect(paths()).toEqual(["/audit/runs/7", "/days/2026-11-02", "/tickets/ABC-1/detail", "/tickets/ABC-2/detail"]); // catches a fetch per finding
    expect(rowsOf("Before")).toHaveLength(1);
    expect(screen.getAllByRole("link", { name: /in the day view/ })).toHaveLength(2); // one per finding, none per fetch
  });

  it("hands the client only the ticket fields the UI uses, never the Jira description", async () => {
    const f1 = finding([]);
    callImpl.mockImplementationOnce(async () => ({ blocks: [block()] }));
    callImpl.mockImplementationOnce(async () => ({ ...ticket(), description: "SECRET JIRA BODY", comments: [{ id: "1" }] }));
    const d = await loadAuditDetails(audit([f1]));
    expect(Object.keys(d.tickets["ABC-1"]).sort()).toEqual(["key", "status", "status_category", "summary", "updated"]);
    expect(JSON.stringify(d)).not.toContain("SECRET JIRA BODY");
  });

  it("still renders the audit when the day fetch fails, with the unavailable line", async () => {
    callImpl.mockImplementationOnce(async () => audit([finding([])]));
    callImpl.mockImplementationOnce(async () => {
      throw new realDaemon.DaemonError("boom", 500);
    });
    await page();
    expect(screen.getByRole("heading", { level: 3 }).textContent).toBe("Wrong ticket");
    expect(screen.getByText("Block details unavailable")).toBeTruthy();
  });

  it("still shows the block when only the ticket fetch fails", async () => {
    callImpl.mockImplementationOnce(async () => audit([finding([])]));
    callImpl.mockImplementationOnce(async () => ({ blocks: [block()] }));
    callImpl.mockImplementationOnce(async () => {
      throw new realDaemon.DaemonError("jira down", 502);
    });
    await page();
    expect(rowsOf("Before")).toHaveLength(1);
    expect(screen.queryByText("Block details unavailable")).toBeNull();
  });
});
