import { Field } from "@web/components/Ui/Controls";
import { toast } from "@web/components/Ui/toasts";
import { LuCopy } from "react-icons/lu";

/** A value to take somewhere else. */
export function CopyField({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-end gap-2">
      <Field label={label} className="flex-1">
        {/* It wraps, since people write some of these down. */}
        <output className="block min-h-[34px] select-all rounded-[3px] border border-line-strong bg-surface-2 px-2.5 py-2 font-mono text-[13px] text-ink wrap-anywhere">
          {value}
        </output>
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
