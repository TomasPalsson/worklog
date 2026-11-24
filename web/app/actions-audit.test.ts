// saveAuditNote: mocks only the daemon transport and next/cache.

import { beforeAll, beforeEach, describe, expect, it, mock } from "bun:test";

const revalidateImpl = mock((_path: string, _type?: string) => {});
mock.module("next/cache", () => ({
  revalidatePath: (path: string, type?: string) => revalidateImpl(path, type),
}));

const callImpl = mock(async (_m: string, _p: string, _b?: unknown): Promise<unknown> => ({}));
const realDaemon = { ...(await import("@/lib/daemon")) };
mock.module("@/lib/daemon", () => ({
  ...realDaemon,
  call: (m: string, p: string, b?: unknown) => callImpl(m, p, b),
}));

let saveAuditNote: typeof import("./actions-audit").saveAuditNote;
beforeAll(async () => {
  saveAuditNote = (await import("./actions-audit")).saveAuditNote;
});
beforeEach(() => {
  revalidateImpl.mockReset();
  callImpl.mockReset();
  callImpl.mockImplementation(async () => ({ id: 5 }));
});

describe("saveAuditNote", () => {
  it("POSTs the note to the finding's note route and revalidates the audit pages", async () => {
    const r = await saveAuditNote(5, "check with Jón");
    expect(callImpl).toHaveBeenCalledWith("POST", "/audit/findings/5/note", { note: "check with Jón" });
    expect(r).toEqual({ ok: true, data: { id: 5 } as never });
    expect(revalidateImpl).toHaveBeenCalledWith("/audit", "layout");
  });

  it("sends Icelandic text exactly as typed (catches trim/ascii-fold)", async () => {
    const text = "  Þórður á að skila æfingu í ðag  ";
    await saveAuditNote(5, text);
    expect(callImpl.mock.calls[0][2]).toEqual({ note: text });
  });

  it("sends null for an empty box so the note clears (catches sending \"\")", async () => {
    await saveAuditNote(5, "");
    expect(callImpl.mock.calls[0][2]).toEqual({ note: null });
  });

  it.each([0, -1, 1.5, Number.NaN])("rejects finding id %p without calling the daemon", async (id) => {
    const r = await saveAuditNote(id, "x");
    expect(r).toEqual({ ok: false, error: "invalid finding id" });
    expect(callImpl).not.toHaveBeenCalled();
  });

  it("returns the daemon error instead of swallowing it, and does not revalidate", async () => {
    callImpl.mockImplementationOnce(async () => {
      throw new Error("finding 5 not found");
    });
    const r = await saveAuditNote(5, "x");
    expect(r).toEqual({ ok: false, error: "finding 5 not found" });
    expect(revalidateImpl).not.toHaveBeenCalled();
  });

  it("reports a revalidation failure after a successful write", async () => {
    revalidateImpl.mockImplementationOnce(() => {
      throw new Error("boom");
    });
    const r = await saveAuditNote(5, "x");
    expect(r).toEqual({ ok: false, error: "write succeeded but page refresh failed: boom" });
  });
});
