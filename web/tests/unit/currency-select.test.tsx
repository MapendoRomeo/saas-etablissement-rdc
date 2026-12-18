import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { CurrencySelect } from "@/components/patterns/currency-select";
import { FormField } from "@/components/patterns/form-field";

describe("CurrencySelect", () => {
  it("affiche la devise sélectionnée et son label", () => {
    render(
      <FormField id="devise" label="Devise">
        <CurrencySelect defaultValue="USD" />
      </FormField>,
    );

    const trigger = screen.getByRole("combobox", { name: "Devise" });
    expect(trigger).toHaveTextContent("USD");
    expect(trigger).toHaveAttribute("aria-expanded", "false");
  });

  it("propose uniquement USD et CDF puis notifie le changement", async () => {
    const user = userEvent.setup();
    const onValueChange = vi.fn();
    render(
      <FormField id="devise" label="Devise">
        <CurrencySelect defaultValue="USD" onValueChange={onValueChange} />
      </FormField>,
    );

    const trigger = screen.getByRole("combobox", { name: "Devise" });
    await user.click(trigger);

    const options = await screen.findAllByRole("option");
    expect(options.map((option) => option.textContent?.trim())).toEqual([
      "USD",
      "CDF",
    ]);

    await user.click(options[1]);
    expect(onValueChange).toHaveBeenCalledWith("CDF");
    expect(trigger).toHaveTextContent("CDF");
  });

  it("est désactivé quand disabled est passé", () => {
    render(
      <FormField id="devise" label="Devise">
        <CurrencySelect defaultValue="USD" disabled />
      </FormField>,
    );

    expect(screen.getByRole("combobox", { name: "Devise" })).toBeDisabled();
  });
});
