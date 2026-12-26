import type { Metadata } from "next";
import { EcranRemises } from "@/features/finance/remises";

export const metadata: Metadata = {
  title: "Remises",
  description: "Demandes de remise et d'exonération, et leur décision.",
};

export default function Page() {
  return <EcranRemises />;
}
