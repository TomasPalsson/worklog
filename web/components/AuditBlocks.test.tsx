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
});
const show = (f: Finding, d: ReturnType<typeof details> | null = details()) => render(<AuditRun audit={audit([f])} details={d} />);
const change = (label: string) => [...document.querySelectorAll(".au-change")].find((p) => p.textContent?.startsWith(`${label}:`));
const marks = () => [...document.querySelectorAll(".au-mark")].map((m) => m.textContent);

describe("block row (FR-22)", () => {
  it("shows time, length, folder, ticket with title and status, text, sources", () => {
    show(finding([]));
    const row = document.querySelector(".au-block") as HTMLElement;
    const text = row.textContent as string;
    expect(text).toContain("1h"); // length
    expect(text).toContain("acme");
    expect(text).toContain("ABC-1 · Login fixes · In Progress");
    expect(text).toContain("fix login");
    expect(text).toContain("claude_prompt ×5, git_commit ×3");
    expect(row.querySelector("strong")?.textContent).toMatch(/^\d\d:\d\d–\d\d:\d\d$/);
  });

  it("says Not synced for null and for an empty tempo id, Synced for a real one", () => {
    show(finding([]), details([block({ tempo_worklog_id: "" })]));
    expect(screen.getByText("Not synced to Tempo")).toBeTruthy(); // catches treating "" as synced
    cleanup();
    show(finding([]), details([block({ tempo_worklog_id: null })]));
    expect(screen.getByText("Not synced to Tempo")).toBeTruthy();
    cleanup();
    show(finding([]), details([block({ tempo_worklog_id: "123" })]));
    expect(screen.getByText("Synced to Tempo")).toBeTruthy();
  });

  it("says Personal or Work", () => {
    show(finding([]), details([block({ is_personal: true })]));
    expect(screen.getByText("Personal")).toBeTruthy();
    cleanup();
    show(finding([]));
    expect(screen.getByText("Work")).toBeTruthy();
  });

  it("lists every block the finding touches, from expect and from steps", () => {
    const f = finding([{ kind: "describe", block: on(6), description: "x" }]);
    show(f, details([block(), block({ id: 6, description: "other" })]));
    expect(document.querySelectorAll(".au-block")).toHaveLength(2); // catches listing only expect or only steps
  });

  it("names no ticket when the block has none, without crashing on a missing ticket fetch", () => {
    show(finding([]), details([block({ jira_issue: null })], []));
    expect(screen.getByText("No ticket")).toBeTruthy();
    cleanup();
    show(finding([]), details([block()], []));
    expect(screen.getByText("ABC-1")).toBeTruthy(); // key alone when the ticket fetch failed
  });

  it("keeps Icelandic text as typed", () => {
    show(finding([]), details([block({ description: "Þýðing á vef — lagfæring" })]));
    expect(screen.getByText("Þýðing á vef — lagfæring")).toBeTruthy();
  });

  it("links each block to the day view (FR-25)", () => {
    show(finding([]));
    expect(screen.getByRole("link", { name: /^Open \d\d:\d\d–\d\d:\d\d in the day view$/ }).getAttribute("href")).toBe("/2026-11-02/block/5");
  });
});

describe("before → after (FR-23)", () => {
  it("strikes the old ticket and highlights the new one, with titles", () => {
    show(finding([{ kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } }]), details([block()], [ticket(), ticket({ key: "ABC-2", summary: "Billing" })]));
    expect(change("Ticket")?.querySelector("del")?.textContent).toBe("ABC-1 Login fixes");
    expect(change("Ticket")?.querySelector("ins")?.textContent).toBe("ABC-2 Billing");
  });

  it("shows none for a removed ticket", () => {
    show(finding([{ kind: "assign", block: on(5), ticket: null }]));
    expect(change("Ticket")?.querySelector("ins")?.textContent).toBe("none");
  });

  it("shows both new lengths for a split", () => {
    show(finding([{ kind: "split", block: on(5), first_minutes: 20 }]));
    expect(change("Length")?.querySelector("del")?.textContent).toBe("1h");
    expect(change("Length")?.querySelector("ins")?.textContent).toBe("20m + 40m"); // catches showing only the first part
  });

  it("shows text, length and personal changes", () => {
    show(
      finding([
        { kind: "describe", block: on(5), description: "Lagfæring á innskráningu" },
        { kind: "duration", block: on(5), minutes: 90 },
        { kind: "personal", block: on(5), is_personal: true },
      ]),
    );
    expect(change("Text")?.querySelector("del")?.textContent).toBe("fix login");
    expect(change("Text")?.querySelector("ins")?.textContent).toBe("Lagfæring á innskráningu");
    expect(change("Length")?.querySelector("ins")?.textContent).toBe("1h 30m");
    expect(change("Personal")?.textContent).toContain("no");
  });

  it("chains steps on one field: old value from the block, new value from the last step", () => {
    show(
      finding([
        { kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } },
        { kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-3" } },
      ]),
    );
    expect(document.querySelectorAll(".au-change")).toHaveLength(1);
    expect(change("Ticket")?.querySelector("del")?.textContent).toBe("ABC-1 Login fixes"); // catches taking the first step's value as old
    expect(change("Ticket")?.querySelector("ins")?.textContent).toBe("ABC-3");
  });

  it("shows nothing for a block the steps do not touch", () => {
    show(finding([{ kind: "describe", block: on(6), description: "x" }]), details([block(), block({ id: 6 })]));
    expect(document.querySelectorAll(".au-change")).toHaveLength(1); // only block 6's
    expect(document.querySelectorAll(".au-block")[0].querySelector(".au-change")).toBeNull();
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

  it("renders the marks on the block row", () => {
    show(finding([]), details([block()], [ticket({ summary: "Billing export", status_category: "done", updated: "2026-10-01T00:00:00Z" })]));
    expect(marks()).toEqual(["Ticket was Done before this day", "Ticket title shares no word with the block text or folder"]);
  });
});

describe("unavailable details", () => {
  it("says so when no details were fetched, and when a block is missing", () => {
    show(finding([]), null);
    expect(screen.getByText("Block details unavailable")).toBeTruthy();
    cleanup();
    show(finding([]), details([]));
    expect(screen.getByText("Block details unavailable")).toBeTruthy(); // catches rendering the rows that exist and hiding the gap
  });

  it("shows no block section for a finding that touches no block", () => {
    show(finding([{ kind: "scale_day", day: "2026-11-02", candidates: ["A-1"] }], { expect: [] }));
    expect(screen.queryByText("Block details unavailable")).toBeNull();
    expect(document.querySelector(".au-blocks")).toBeNull();
  });

  it("keeps an applied finding's blocks behind a Show what changed disclosure", () => {
    show(finding([{ kind: "describe", block: on(5), description: "new" }], { status: "applied" }));
    const btn = screen.getByRole("button", { name: "Show what changed" });
    expect(btn.getAttribute("aria-expanded")).toBe("false");
    expect(document.querySelector(".au-block")).toBeNull(); // collapsed by default
    fireEvent.click(btn);
    expect(btn.getAttribute("aria-expanded")).toBe("true");
    expect(change("Text")?.querySelector("ins")?.textContent).toBe("new"); // old → new kept as the record
    fireEvent.click(btn);
    expect(document.querySelector(".au-block")).toBeNull();
  });

  it("shows the old ticket from the fingerprint on an applied finding whose block already has the new one", () => {
    const f = finding([{ kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } }], { status: "applied" });
    show(f, details([block({ jira_issue: "ABC-2" })], [ticket({ key: "ABC-2", summary: "Billing" }), ticket()]));
    fireEvent.click(screen.getByRole("button", { name: "Show what changed" }));
    expect(change("Ticket")?.querySelector("del")?.textContent).toBe("ABC-1 Login fixes"); // catches new → new
    expect(change("Ticket")?.querySelector("ins")?.textContent).toBe("ABC-2 Billing");
  });

  it("shows only 'now' plus the new value when the old text is not known, never a fake old", () => {
    show(finding([{ kind: "describe", block: on(5), description: "new text" }], { status: "applied" }));
    fireEvent.click(screen.getByRole("button", { name: "Show what changed" }));
    expect(change("Text")?.querySelector("del")).toBeNull();
    expect(change("Text")?.textContent).toBe("Text: now new text");
  });

  it("takes the old length from the fingerprint on a settled finding", () => {
    show(finding([{ kind: "split", block: on(5), first_minutes: 20 }], { status: "failed", error: "x" }), details([block({ duration_seconds: 1200 })]));
    expect(change("Length")?.querySelector("del")?.textContent).toBe("1h"); // fingerprint 09:00–10:00, not the live 20m
    expect(change("Length")?.querySelector("ins")?.textContent).toBe("20m + 40m");
  });

  it("has no disclosure on an open finding", () => {
    show(finding([]));
    expect(screen.queryByRole("button", { name: /what changed/ })).toBeNull();
  });

  it("keeps a ticket key in one nowrap span", () => {
    show(finding([{ kind: "assign", block: on(5), ticket: { ref: "key", key: "ABC-2" } }]));
    expect([...document.querySelectorAll(".au-change .au-key")].map((k) => k.textContent)).toEqual(["ABC-1", "ABC-2"]);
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
    expect(document.querySelectorAll(".au-block")).toHaveLength(2);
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
    expect(document.querySelectorAll(".au-block")).toHaveLength(1);
    expect(screen.queryByText("Block details unavailable")).toBeNull();
  });
});
