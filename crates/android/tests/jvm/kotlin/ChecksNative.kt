@file:JvmName("ChecksNative")

package com.yrfns.farhand.core

// Written in `tests/jvm/lib.rs`.

internal external fun sample(kind: String): Any
internal external fun echo(kind: String, value: Any): Any
internal external fun enumConstant(kind: String, place: Int): Any

internal external fun tryBackend(backend: HostBackend): Array<String>
internal external fun pumpHost(backend: HostBackend, pictures: Int): Long
internal external fun pumpViewer(events: ViewerEvents, pictures: Int, size: Int)
internal external fun nodeEvents(events: NodeEvents)
internal external fun viewerEvents(events: ViewerEvents)

internal external fun openThing(): Long
internal external fun useThing(thing: Long, micros: Long)
internal external fun closeThing(thing: Long)
internal external fun livingThings(): Long
internal external fun openCaller(events: NodeEvents): Long
internal external fun panic()
