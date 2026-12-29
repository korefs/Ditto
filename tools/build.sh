# compila com o motor de correção; o que ele escreve em AppData fica dentro de target (caminho curto que o Visual Studio aceita)
mkdir -p "$(dirname "$0")/../target/c"
export CMAKE="C:/Program Files/CMake/bin/cmake.exe" LOCALAPPDATA="$(cygpath -w "$(cd "$(dirname "$0")/.." && pwd)/target/c")"
exec cargo "$@"
