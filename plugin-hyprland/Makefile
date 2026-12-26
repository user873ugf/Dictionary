CXXFLAGS ?= -O2
CXXFLAGS += -shared -fPIC -std=c++2b -Wall

# Só o g++ precisa desta opção (sem ela, o plugin não descarrega).
ifeq ($(shell $(CXX) --version | grep -c clang),0)
    CXXFLAGS += -fno-gnu-unique
endif

DEPS = pixman-1 libdrm hyprland pangocairo libinput libudev wayland-server xkbcommon

dicionario-marcas.so: main.cpp marcas.cpp marcas.hpp
	$(CXX) $(CXXFLAGS) main.cpp marcas.cpp -o $@ $$(pkg-config --cflags $(DEPS))

clean:
	rm -f dicionario-marcas.so

.PHONY: clean
