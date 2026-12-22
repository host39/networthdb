import { useRef, useState } from "react";
import { LuUpload } from "react-icons/lu";

export function FileDrop({
  title,
  note,
  accept,
  file,
  onFile,
}: {
  title: string;
  note: string;
  accept: string;
  file: File | null;
  onFile: (file: File) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  const [over, setOver] = useState(false);
  const take = (files: FileList | null) => {
    const first = files?.[0];
    if (first) onFile(first);
  };
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: dropping is the pointer's way; the button below does the same
    <div
      className={`flex flex-col items-center gap-2 rounded-md border-2 border-dashed px-4 py-6 text-center ${
        over ? "border-accent bg-selected" : "border-line-strong"
      }`}
      onDragOver={(event) => {
        event.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(event) => {
        event.preventDefault();
        setOver(false);
        take(event.dataTransfer.files);
      }}
    >
      <LuUpload size={20} aria-hidden className="text-muted" />
      <b className="max-w-full font-semibold break-words">{file ? file.name : title}</b>
      <span className="text-xs text-muted">{note}</span>
      <input
        ref={input}
        type="file"
        accept={accept}
        className="hidden"
        aria-label={title}
        onChange={(event) => take(event.target.files)}
      />
      <button type="button" className="btn btn-small" onClick={() => input.current?.click()}>
        {file ? "Choose Another File" : "Choose File"}
      </button>
    </div>
  );
}
