// Compiles the editor's two GPUI shaders with Windows' own d3dcompiler, so the app can be
// cross-built from Linux, where Microsoft's fxc.exe does not run.
//   gcc tools/shaders.c -o shaders.exe -ld3dcompiler_47 && shaders.exe <color_text_raster.hlsl> <out.rs>
#define COBJMACROS
#include <windows.h>
#include <d3dcompiler.h>
#include <stdio.h>
int wmain(int n, wchar_t **a) {
  if (n != 3) return 2;
  FILE *f = _wfopen(a[2], L"wb");
  if (!f) return 3;
  const char *entry[] = {"emoji_rasterization_vertex", "emoji_rasterization_fragment"};
  const char *target[] = {"vs_4_1", "ps_4_1"};
  const char *name[] = {"EMOJI_RASTERIZATION_VERTEX_BYTES", "EMOJI_RASTERIZATION_FRAGMENT_BYTES"};
  for (int i = 0; i < 2; i++) {
    ID3DBlob *code = 0, *err = 0, *small = 0;
    HRESULT hr = D3DCompileFromFile(a[1], 0, D3D_COMPILE_STANDARD_FILE_INCLUDE, entry[i], target[i], D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &err);
    if (FAILED(hr)) { printf("%s\n", err ? (char *)ID3D10Blob_GetBufferPointer(err) : "no file"); return 1; }
    if (SUCCEEDED(D3DStripShader(ID3D10Blob_GetBufferPointer(code), ID3D10Blob_GetBufferSize(code), D3DCOMPILER_STRIP_REFLECTION_DATA, &small))) code = small;
    unsigned char *p = ID3D10Blob_GetBufferPointer(code);
    SIZE_T len = ID3D10Blob_GetBufferSize(code);
    fprintf(f, "const %s: &[u8] = &[", name[i]);
    for (SIZE_T k = 0; k < len; k++) fprintf(f, "%s%u,", k % 24 ? "" : "\n", p[k]);
    fprintf(f, "\n];\n");
    printf("%s %u bytes\n", entry[i], (unsigned)len);
  }
  return fclose(f);
}
