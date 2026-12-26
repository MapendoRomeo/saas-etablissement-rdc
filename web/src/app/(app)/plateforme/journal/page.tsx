import type { Metadata } from "next";
import { EcranJournal } from "@/features/plateforme/journal";

export const metadata: Metadata = {
  title: "Journal de la plateforme",
  description: "Ce que la plateforme a fait, école par école.",
};

export default function Page() {
  return <EcranJournal />;
}
