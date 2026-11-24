import Link from "next/link";
import { notFound } from "next/navigation";
import { AuditRun } from "@/components/AuditRun";
import { fetchAudit } from "@/lib/daemonAudit";

export const metadata = {
  title: "Audit · worklog",
};

export const dynamic = "force-dynamic";

export default async function AuditRunPage({ params }: { params: Promise<{ id: string }> }) {
  const id = Number((await params).id);
  if (!Number.isInteger(id) || id <= 0) notFound();
  const audit = await fetchAudit(id).catch((err) => {
    console.error("Audit: fetch failed", err);
    return null;
  });
  if (!audit) notFound();
  return (
    <>
      <Link href="/audit" prefetch={false}>
        ← All audits
      </Link>
      <h1>
        {audit.period.start} – {audit.period.end}
      </h1>
      <AuditRun audit={audit} />
    </>
  );
}
