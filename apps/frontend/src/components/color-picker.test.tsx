import { fireEvent, render, screen } from "@testing-library/react";
import { Activity, useState } from "react";
import { describe, expect, it, vi, type Mock } from "vitest";

import { ColorPicker } from "./color-picker";

/** A form field that takes back every colour the picker gives, as forms do. */
function Controlled({ initial, onChange }: { initial: string; onChange?: (c: string) => void }) {
  const [color, setColor] = useState(initial);
  return (
    <ColorPicker
      value={color}
      onChange={(next) => {
        setColor(next);
        onChange?.(next);
      }}
    />
  );
}

const open = (name = /^Color: /) => fireEvent.click(screen.getByRole("button", { name }));
const lastCall = (fn: Mock<(color: string) => void>) => fn.mock.calls.at(-1)?.[0];

describe("ColorPicker", () => {
  it("shows the colour and its code, named after what it colours", () => {
    render(<ColorPicker value="#c44a73" onChange={vi.fn()} label="Category color" />);
    expect(screen.getByRole("button", { name: "Category color: #C44A73" })).toBeInTheDocument();
  });

  it("offers a saturation and brightness area, a hue slider, hex and RGB fields", async () => {
    render(<ColorPicker value="#ff0000" onChange={vi.fn()} />);
    open();
    expect(
      await screen.findByRole("slider", { name: "Saturation and brightness" }),
    ).toHaveAttribute("aria-valuetext", "Saturation 100%, brightness 100%");
    expect(screen.getByRole("slider", { name: "Hue" })).toHaveAttribute("aria-valuenow", "0");
    expect(screen.getByPlaceholderText("#A0ABB0")).toHaveValue("#FF0000");
    expect(screen.getByRole("textbox", { name: "Red" })).toHaveValue("255");
    expect(screen.getByRole("textbox", { name: "Green" })).toHaveValue("0");
    expect(screen.getByRole("textbox", { name: "Blue" })).toHaveValue("0");
  });

  it("applies a full hex code as it is typed, a short one on Enter", async () => {
    const onChange = vi.fn();
    render(<Controlled initial="#ff0000" onChange={onChange} />);
    open();
    const hex = await screen.findByPlaceholderText("#A0ABB0");

    fireEvent.change(hex, { target: { value: "#4C93C" } });
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.change(hex, { target: { value: "#4C93CC" } });
    expect(lastCall(onChange)).toBe("#4c93cc");
    expect(screen.getByRole("textbox", { name: "Blue" })).toHaveValue("204");

    fireEvent.change(hex, { target: { value: "0af" } });
    fireEvent.keyDown(hex, { key: "Enter" });
    expect(lastCall(onChange)).toBe("#00aaff");
  });

  it("puts back the colour when the typed code is not one", async () => {
    const onChange = vi.fn();
    render(<ColorPicker value="#ff0000" onChange={onChange} />);
    open();
    const hex = await screen.findByPlaceholderText("#A0ABB0");
    fireEvent.change(hex, { target: { value: "#zz" } });
    fireEvent.blur(hex);
    expect(hex).toHaveValue("#FF0000");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("sets a channel from its field, and steps it with the arrow keys", async () => {
    const onChange = vi.fn();
    render(<Controlled initial="#000000" onChange={onChange} />);
    open();
    const green = await screen.findByRole("textbox", { name: "Green" });

    fireEvent.change(green, { target: { value: "128" } });
    expect(lastCall(onChange)).toBe("#008000");
    fireEvent.change(green, { target: { value: "999" } });
    expect(lastCall(onChange)).toBe("#008000");

    fireEvent.keyDown(green, { key: "ArrowUp" });
    expect(lastCall(onChange)).toBe("#008100");
    fireEvent.keyDown(green, { key: "ArrowDown", shiftKey: true });
    expect(lastCall(onChange)).toBe("#007700");
  });

  it("moves with the keyboard on the area and the hue slider", async () => {
    const onChange = vi.fn();
    render(<Controlled initial="#ff0000" onChange={onChange} />);
    open();
    const area = await screen.findByRole("slider", { name: "Saturation and brightness" });
    fireEvent.keyDown(area, { key: "ArrowDown", shiftKey: true });
    expect(lastCall(onChange)).toBe("#e60000");

    const hue = screen.getByRole("slider", { name: "Hue" });
    fireEvent.keyDown(hue, { key: "ArrowRight", shiftKey: true });
    fireEvent.keyDown(hue, { key: "ArrowRight", shiftKey: true });
    expect(hue).toHaveAttribute("aria-valuenow", "20");
    // Brightness kept at 90 %, red still leading, blue still off.
    expect(lastCall(onChange)).toMatch(/^#e64[cd]00$/);
  });

  it("keeps the hue of a colour taken down to grey", async () => {
    const onChange = vi.fn();
    render(<Controlled initial="#00ff00" onChange={onChange} />);
    open();
    const area = await screen.findByRole("slider", { name: "Saturation and brightness" });
    for (let i = 0; i < 10; i++) fireEvent.keyDown(area, { key: "ArrowLeft", shiftKey: true });
    expect(lastCall(onChange)).toBe("#ffffff");

    fireEvent.keyDown(area, { key: "ArrowRight", shiftKey: true });
    // Back to a pale green, not a pale red: the hue survived the grey.
    expect(lastCall(onChange)).toMatch(/^#e[56]ffe[56]$/);
  });

  it("picks a suggested tone in one click and marks it", async () => {
    const onChange = vi.fn();
    render(<Controlled initial="#ff0000" onChange={onChange} />);
    open();
    const tone = await screen.findByRole("button", { name: "Use color #64A067" });
    expect(tone).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(tone);
    expect(lastCall(onChange)).toBe("#64a067");
    expect(tone).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Color: #64A067" })).toBeInTheDocument();
  });

  it("follows a colour set from outside without calling back", () => {
    const onChange = vi.fn();
    const { rerender } = render(<ColorPicker value="#ff0000" onChange={onChange} />);
    rerender(<ColorPicker value="#4F9A92" onChange={onChange} />);
    expect(screen.getByRole("button", { name: "Color: #4F9A92" })).toBeInTheDocument();
    open();
    expect(screen.getByRole("textbox", { name: "Red" })).toHaveValue("79");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("keeps a hex being typed when its phone screen is shown again", async () => {
    // A phone screen kept under another one is a hidden <Activity>, whose
    // effects run again when it is shown.
    const onChange = vi.fn();
    const view = (hidden: boolean) => (
      <Activity mode={hidden ? "hidden" : "visible"}>
        <ColorPicker value="#ef4444" onChange={onChange} />
      </Activity>
    );
    const { rerender } = render(view(false));
    open();
    const hex = await screen.findByPlaceholderText("#A0ABB0");
    fireEvent.change(hex, { target: { value: "#12ab" } });

    rerender(view(true));
    rerender(view(false));

    expect(screen.getByPlaceholderText("#A0ABB0")).toHaveValue("#12ab");
    expect(onChange).not.toHaveBeenCalled();
  });
});
