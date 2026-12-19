import { describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router";
import { useListNavigation } from "./useListNavigation";

function Harness() {
  const navigation = useListNavigation(25);
  const location = useLocation();
  return (
    <>
      <button
        type="button"
        onClick={() => {
          navigation.setFilter("direction", "asc");
          navigation.setFilter("sort", "release");
        }}
      >
        apply both
      </button>
      <output data-testid="search">{location.search}</output>
    </>
  );
}

describe("useListNavigation", () => {
  it("merges two filter changes made in the same tick", () => {
    render(
      <MemoryRouter initialEntries={["/library/releases"]}>
        <Harness />
      </MemoryRouter>,
    );
    fireEvent.click(screen.getByRole("button", { name: "apply both" }));
    const search = new URLSearchParams(screen.getByTestId("search").textContent ?? "");
    expect(search.get("sort")).toBe("release");
    expect(search.get("direction")).toBe("asc");
  });
});
