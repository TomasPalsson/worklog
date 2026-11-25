import Link from "next/link";
import { notFound } from "next/navigation";
import { findingsLabel, kindLabel, periodLabel } from "@/components/AuditList";
import { AuditRun } from "@/components/AuditRun";
import { DaemonError } from "@/lib/daemon";
import { fetchAudit } from "@/lib/daemonAudit";

export const metadata = {
  title: "Audit · worklog",
};

export const dynamic = "force-dynamic";

export default async function AuditRunPage({ params }: { params: Promise<{ id: string }> }) {
  const id = Number((await params).id);
  if (!Number.isInteger(id) || id <= 0) notFound();
  let audit;
  try {
    audit = await fetchAudit(id);
  } catch (err) {
    if (err instanceof DaemonError && err.status === 404) notFound();
    console.error("Audit: fetch failed", err);
    return (
      <>
        <Link className="au-back" href="/audit" prefetch={false}>
          ← All audits
        </Link>
        <div className="au-state" role="alert">
          <p>Couldn’t load this audit: {(err as Error).message}</p>
          <Link className="au-back" href={`/audit/${id}`} prefetch={false}>
            Retry
          </Link>
        </div>
      </>
    );
  }
  return (
    <>
      <Link className="au-back" href="/audit" prefetch={false}>
        ← All audits
      </Link>
      <h1>
        {kindLabel(audit)}: {periodLabel(audit)}
      </h1>
      <p className="au-counts">
        {findingsLabel(audit.findings.length)} · {audit.findings.filter((f) => f.status === "open").length} open ·{" "}
        {audit.findings.filter((f) => f.note).length} noted
      </p>
      <AuditRun audit={audit} />
    </>
  );
}
