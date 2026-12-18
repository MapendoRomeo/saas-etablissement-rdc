import { render, screen } from "@testing-library/react";
import { Check, CircleAlert, Pencil } from "lucide-react";
import { describe, expect, it } from "vitest";
import {
  StatusBadge,
  statusToneClasses,
  type StatusTone,
} from "@/components/patterns/status-badge";

describe("StatusBadge", () => {
  it("combine une icône décorative, un libellé et la couleur du ton", () => {
    render(
      <StatusBadge tone="success" icon={Check}>
        Présent
      </StatusBadge>,
    );

    const label = screen.getByText("Présent");
    const badge = label.closest("[data-slot='status-badge']");
    expect(badge).not.toBeNull();
    expect(badge).toHaveClass("bg-success-bg", "text-success-600");

    const icon = badge?.querySelector("svg");
    expect(icon).not.toBeNull();
    expect(icon).toHaveAttribute("aria-hidden", "true");
  });

  it("couvre les cinq tons du design system", () => {
    const tones = Object.keys(statusToneClasses) as StatusTone[];
    render(
      <>
        {tones.map((tone) => (
          <StatusBadge
            key={tone}
            tone={tone}
            icon={tone === "danger" ? CircleAlert : Pencil}
          >
            {tone}
          </StatusBadge>
        ))}
      </>,
    );

    for (const tone of tones) {
      expect(screen.getByText(tone)).toHaveClass(
        ...statusToneClasses[tone].split(" "),
      );
    }
  });
});
