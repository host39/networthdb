import { toString as qrCode } from "qrcode";
import { useEffect, useState } from "react";

/** The secret of a new authenticator, drawn in this page and never sent anywhere. */
export function TotpSecret({ secret }: { secret: { uri: string; secret: string } }) {
  const [image, setImage] = useState<string>();
  useEffect(() => {
    let current = true;
    qrCode(secret.uri, { type: "svg", margin: 2 }).then((svg) => {
      if (current) setImage(`data:image/svg+xml;utf8,${encodeURIComponent(svg)}`);
    });
    return () => {
      current = false;
    };
  }, [secret.uri]);
  return (
    <div className="flex flex-col items-center gap-2">
      {image && (
        <img src={image} alt="QR code for the authenticator app" className="size-44 bg-white" />
      )}
      <p className="mono text-center break-all">{secret.secret}</p>
    </div>
  );
}
