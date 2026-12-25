import type { Metadata } from "next";
import { Suspense } from "react";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { DiagnosticSupport } from "@/features/abonnements/support";

export const metadata: Metadata = { title: "Diagnostic d'un établissement" };

type PageProps = { params: Promise<{ id: string }> };

async function Contenu({ params }: PageProps) {
  const { id } = await params;
  return <DiagnosticSupport id={id} />;
}

export default function Page({ params }: PageProps) {
  return (
    <Suspense fallback={<SkeletonTable />}>
      <Contenu params={params} />
    </Suspense>
  );
}
