import type { Metadata } from "next";
import { EcranNotifications } from "@/features/notifications/ecran";

export const metadata: Metadata = {
  title: "Notifications",
  description: "Vos notifications, vos préférences et les annonces.",
};

export default function Page() {
  return <EcranNotifications />;
}
