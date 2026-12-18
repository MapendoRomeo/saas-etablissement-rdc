import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Checkbox } from "@/components/ui/checkbox";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";

describe("Checkbox", () => {
  it("bascule entre coché et non coché", async () => {
    const user = userEvent.setup();
    render(<Checkbox aria-label="Élève présent" />);

    const checkbox = screen.getByRole("checkbox", { name: "Élève présent" });
    expect(checkbox).toHaveAttribute("aria-checked", "false");

    await user.click(checkbox);
    expect(checkbox).toHaveAttribute("aria-checked", "true");

    await user.click(checkbox);
    expect(checkbox).toHaveAttribute("aria-checked", "false");
  });

  it("expose l'état indéterminé aux technologies d'assistance", () => {
    render(
      <Checkbox
        aria-label="Tout sélectionner"
        checked="indeterminate"
        onCheckedChange={() => {}}
      />,
    );

    expect(
      screen.getByRole("checkbox", { name: "Tout sélectionner" }),
    ).toHaveAttribute("aria-checked", "mixed");
  });

  it("notifie les changements et respecte l'état désactivé", async () => {
    const user = userEvent.setup();
    const onCheckedChange = vi.fn();
    render(
      <>
        <Checkbox aria-label="Actif" onCheckedChange={onCheckedChange} />
        <Checkbox aria-label="Inactif" disabled />
      </>,
    );

    await user.click(screen.getByRole("checkbox", { name: "Actif" }));
    expect(onCheckedChange).toHaveBeenCalledWith(true);

    const disabled = screen.getByRole("checkbox", { name: "Inactif" });
    expect(disabled).toBeDisabled();
    await user.click(disabled);
    expect(disabled).toHaveAttribute("aria-checked", "false");
  });
});

describe("RadioGroup", () => {
  it("sélectionne une seule option", async () => {
    const user = userEvent.setup();
    render(
      <RadioGroup aria-label="Devise" defaultValue="USD">
        <RadioGroupItem value="USD" aria-label="USD" />
        <RadioGroupItem value="CDF" aria-label="CDF" />
      </RadioGroup>,
    );

    const usd = screen.getByRole("radio", { name: "USD" });
    const cdf = screen.getByRole("radio", { name: "CDF" });
    expect(usd).toHaveAttribute("aria-checked", "true");

    await user.click(cdf);
    expect(cdf).toHaveAttribute("aria-checked", "true");
    expect(usd).toHaveAttribute("aria-checked", "false");
  });
});

describe("Switch", () => {
  it("bascule l'interrupteur", async () => {
    const user = userEvent.setup();
    render(<Switch aria-label="Notifications" />);

    const toggle = screen.getByRole("switch", { name: "Notifications" });
    expect(toggle).toHaveAttribute("aria-checked", "false");

    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-checked", "true");
  });
});
