import { invoke } from "@tauri-apps/api/core";

export async function openPrintPreview(html) {
  if ("__TAURI_INTERNALS__" in window)
    return invoke("open_print_preview", {
      html: html.replace(
        "</body>",
        '<script>window.addEventListener("load",()=>window.print())</script></body>',
      ),
    });
  const iframe = document.createElement("iframe");
  iframe.title = "Invoice print preview";
  iframe.style.cssText =
    "position:fixed;width:0;height:0;border:0;left:-9999px";
  document.body.appendChild(iframe);
  iframe.contentDocument.open();
  iframe.contentDocument.write(html);
  iframe.contentDocument.close();
  iframe.contentWindow.onafterprint = () => iframe.remove();
  setTimeout(() => {
    iframe.contentWindow.focus();
    iframe.contentWindow.print();
  }, 300);
}
