import { afterEach, describe, expect, mock, test } from "bun:test";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ConfirmDeleteButton } from "@web/components/Button/ConfirmDeleteButton";
import { NotificationProvider } from "@web/contexts/Notifications/Context";

afterEach(() => {
  cleanup();
});

function renderButton(onDelete: () => Promise<void>) {
  render(
    <NotificationProvider>
      <ConfirmDeleteButton
        confirmMessage="Delete this tag?"
        title="Delete Tag"
        onDelete={onDelete}
      />
    </NotificationProvider>
  );
}

describe("delete button", () => {
  test("asks in an in-app dialog and does nothing when cancelled", () => {
    const onDelete = mock(async () => {});
    const nativeConfirm = mock(() => true);
    window.confirm = nativeConfirm;
    renderButton(onDelete);

    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(screen.getByText("Delete this tag?")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

    expect(screen.queryByRole("dialog")).toBeNull();
    expect(onDelete).not.toHaveBeenCalled();
    expect(nativeConfirm).not.toHaveBeenCalled();
  });

  test("deletes once confirmed", async () => {
    const onDelete = mock(async () => {});
    renderButton(onDelete);

    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    const dialog = screen.getByRole("dialog");
    const confirm = [...dialog.querySelectorAll("button")].find(
      (button) => button.textContent === "Delete"
    );
    if (!confirm) {
      throw new Error("missing confirm button");
    }
    fireEvent.click(confirm);

    await waitFor(() => expect(onDelete).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
