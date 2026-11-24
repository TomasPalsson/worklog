import { AuditList } from "@/components/AuditList";
import { fetchAudits } from "@/lib/daemonAudit";

export const metadata = {
  title: "Audit · worklog",
};

export const dynamic = "force-dynamic";

export default async function AuditPage() {
  const audits = await fetchAudits().catch((err) => {
    console.error("Audit: fetch failed", err);
    return null;
  });
  return (
    <>
      <h1>Audit</h1>
      <AuditList audits={audits} />
    </>
  );
}
