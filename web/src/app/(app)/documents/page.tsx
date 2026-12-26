import type { Metadata } from "next";
import { EcranDocuments } from "@/features/documents/ecran";

export const metadata: Metadata = {
  title: "Documents",
  description: "Pièces de l'établissement, des élèves et du personnel.",
};

export default function Page() {
  return <EcranDocuments />;
}
