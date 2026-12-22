import { Field } from "@web/components/Ui/Controls";
import { toast } from "@web/components/Ui/toasts";
import { LuCopy } from "react-icons/lu";

/** A value to take somewhere else. */
export function CopyField({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-end gap-2">
      <Field label={label} className="flex-1">
        <input
          className="input font-mono text-xs"
          readOnly
          value={value}
          onFocus={(event) => event.target.select()}
        />
      </Field>
      <button
        type="button"
        className="btn h-[34px]"
        onClick={() =>
          navigator.clipboard.writeText(value).then(
            () => toast("Copied"),
            // Without HTTPS there is no clipboard.
            () => toast("Select the text and copy it yourself", "bad")
          )
        }
      >
        <LuCopy size={14} aria-hidden />
        Copy
      </button>
    </div>
  );
}
