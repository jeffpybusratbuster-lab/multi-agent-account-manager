package main

import "C"

import (
	"context"
	"math"
	"runtime/cgo"
	"unsafe"

	"github.com/sagernet/sing-box"
	"github.com/sagernet/sing-box/include"
	"github.com/sagernet/sing-box/option"
	"github.com/sagernet/sing/common/json"
)

func writeError(buf *C.char, capacity C.size_t, msg string) {
	if buf == nil || capacity == 0 {
		return
	}
	size := int(math.MaxInt)
	if uint64(capacity) < uint64(math.MaxInt) {
		size = int(capacity)
	}
	if size <= 0 {
		return
	}
	s := unsafe.Slice((*byte)(unsafe.Pointer(buf)), size)
	if len(s) == 1 {
		s[0] = 0
		return
	}
	n := copy(s[:len(s)-1], msg)
	s[n] = 0
}

//export DiehaoSingBoxStart
func DiehaoSingBoxStart(config *C.char, errorBuffer *C.char, errorCapacity C.size_t) (handle C.size_t) {
	defer func() {
		if recover() != nil {
			writeError(errorBuffer, errorCapacity, "sing-box 初始化异常")
			handle = 0
		}
	}()
	if config == nil {
		writeError(errorBuffer, errorCapacity, "sing-box 配置为空")
		return 0
	}
	ctx := include.Context(context.Background())
	options, err := json.UnmarshalExtendedContext[option.Options](ctx, []byte(C.GoString(config)))
	if err != nil {
		writeError(errorBuffer, errorCapacity, err.Error())
		return 0
	}
	instance, err := box.New(box.Options{Context: ctx, Options: options})
	if err != nil {
		writeError(errorBuffer, errorCapacity, err.Error())
		return 0
	}
	defer func() {
		if handle == 0 {
			_ = instance.Close()
		}
	}()
	if err := instance.Start(); err != nil {
		writeError(errorBuffer, errorCapacity, err.Error())
		return 0
	}
	return C.size_t(cgo.NewHandle(instance))
}

//export DiehaoSingBoxStop
func DiehaoSingBoxStop(rawHandle C.size_t) {
	if rawHandle == 0 {
		return
	}
	defer func() { _ = recover() }()
	handle := cgo.Handle(rawHandle)
	instance, ok := handle.Value().(*box.Box)
	handle.Delete()
	if ok && instance != nil {
		_ = instance.Close()
	}
}

func main() {}
