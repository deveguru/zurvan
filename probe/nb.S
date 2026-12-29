.intel_syntax noprefix
# step(ptrs rdi, n rsi, steps rdx)
.macro STEP name uniq reload align sepv
.globl \name
.if \align
.p2align 6
.endif
\name:
 push rbx; push rbp; push r12
 mov r9,rdi; mov r11,rsi; mov rbp,rdx; xor ebx,ebx
 movsd xmm10,[rip+dt]; unpcklpd xmm10,xmm10
1: xor edx,edx
2: lea r8,[rdx+1]; cmp r8,r11; jge 5f
 mov r10,[r9+rdx*8]; movupd xmm9,[r10+0x10]; movsd xmm8,[r10+0x20]; movsd xmm7,[r10+0x40]
.if \align
.p2align 6
.endif
3:
.if \reload
 mov r10,[r9+rdx*8]
.endif
 mov rdi,[r9+r8*8]; movupd xmm0,[rdi+0x10]; movaps xmm3,xmm9; subpd xmm3,xmm0; movaps xmm4,xmm8; subsd xmm4,[rdi+0x20]
 movaps xmm0,xmm3; mulpd xmm0,xmm3; pshufd xmm1,xmm0,0xee; addsd xmm1,xmm0; movaps xmm0,xmm4; mulsd xmm0,xmm4; addsd xmm0,xmm1; addsd xmm0,[rip+eps]
 sqrtsd xmm1,xmm0; mulsd xmm0,xmm1; movsd xmm1,[rip+dt]; divsd xmm1,xmm0
 movaps xmm5,xmm7; mulsd xmm5,xmm1; movaps xmm6,xmm5; unpcklpd xmm6,xmm6; movaps xmm2,xmm1; mulsd xmm2,[rdi+0x40]; movaps xmm0,xmm2; unpcklpd xmm0,xmm0
.if \uniq
 cmp dword ptr [r10],1; jne 9f
.endif
.if \sepv
 movaps xmm12,xmm0; movaps xmm13,xmm3; mulsd xmm13,xmm2; movsd xmm1,[r10+0x28]; subsd xmm1,xmm13; movsd [r10+0x28],xmm1; pshufd xmm13,xmm3,0xee; mulsd xmm13,xmm2; movsd xmm1,[r10+0x30]; subsd xmm1,xmm13; movsd [r10+0x30],xmm1
.else
 movupd xmm1,[r10+0x28]; mulpd xmm0,xmm3; subpd xmm1,xmm0; movupd [r10+0x28],xmm1
.endif
 movaps xmm1,xmm4; mulsd xmm1,xmm2; movsd xmm0,[r10+0x38]; subsd xmm0,xmm1; movsd [r10+0x38],xmm0
.if \uniq
 cmp dword ptr [rdi],1; jne 9f
.endif
.if \sepv
 movaps xmm0,xmm3; mulsd xmm0,xmm5; addsd xmm0,[rdi+0x28]; movsd [rdi+0x28],xmm0; pshufd xmm0,xmm3,0xee; mulsd xmm0,xmm5; addsd xmm0,[rdi+0x30]; movsd [rdi+0x30],xmm0
.else
 movupd xmm1,[rdi+0x28]; movaps xmm0,xmm3; mulpd xmm0,xmm6; addpd xmm0,xmm1; movupd [rdi+0x28],xmm0
.endif
 movaps xmm0,xmm4; mulsd xmm0,xmm5; addsd xmm0,[rdi+0x38]; movsd [rdi+0x38],xmm0
 add r8,1; cmp r8,r11; jl 3b
5: add rdx,1; cmp rdx,r11; jl 2b
 xor edi,edi
6: mov rsi,[r9+rdi*8]
.if \sepv
 movsd xmm0,[rsi+0x28]; mulsd xmm0,xmm10; addsd xmm0,[rsi+0x10]; movsd [rsi+0x10],xmm0; movsd xmm0,[rsi+0x30]; mulsd xmm0,xmm10; addsd xmm0,[rsi+0x18]; movsd [rsi+0x18],xmm0
.else
 movupd xmm0,[rsi+0x28]; movupd xmm1,[rsi+0x10]; mulpd xmm0,xmm10; addpd xmm0,xmm1; movupd [rsi+0x10],xmm0
.endif
 movsd xmm0,[rsi+0x38]; mulsd xmm0,xmm10; addsd xmm0,[rsi+0x20]; movsd [rsi+0x20],xmm0
 add rdi,1; cmp rdi,r11; jl 6b
 add rbx,1; cmp rbx,rbp; jl 1b
9: pop r12; pop rbp; pop rbx; ret
.endm
.section .rodata
dt: .double 0.001
eps: .double 0.01
.text
STEP full 1 0 0 0
STEP nouniq 0 0 0 0
STEP aligned 1 0 1 0
STEP reload 1 1 0 0
STEP scalarv 1 0 0 1
STEP scalaraligned 0 0 1 1
.section .note.GNU-stack,"",@progbits
