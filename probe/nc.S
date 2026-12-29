.intel_syntax noprefix
.section .rodata
.p2align 4
dt: .double 0.001,0.001
eps: .double 0.01,0.01
.text
# v of body i in registers: xy xmm11, z xmm12
.globl regs
regs:
 push rbx; push rbp
 mov r9,rdi; mov r11,rsi; mov rbp,rdx; xor ebx,ebx
1: xor edx,edx
2: lea r8,[rdx+1]; cmp r8,r11; jge 5f
 mov r10,[r9+rdx*8]; movupd xmm9,[r10+0x10]; movsd xmm8,[r10+0x20]; movsd xmm7,[r10+0x40]; movupd xmm11,[r10+0x28]; movsd xmm12,[r10+0x38]
3: mov rdi,[r9+r8*8]; movupd xmm0,[rdi+0x10]; movaps xmm3,xmm9; subpd xmm3,xmm0; movaps xmm4,xmm8; subsd xmm4,[rdi+0x20]
 movaps xmm0,xmm3; mulpd xmm0,xmm3; pshufd xmm1,xmm0,0xee; addsd xmm1,xmm0; movaps xmm0,xmm4; mulsd xmm0,xmm4; addsd xmm0,xmm1; addsd xmm0,[rip+eps]
 sqrtsd xmm1,xmm0; mulsd xmm0,xmm1; movsd xmm1,[rip+dt]; divsd xmm1,xmm0
 movaps xmm5,xmm7; mulsd xmm5,xmm1; movaps xmm6,xmm5; unpcklpd xmm6,xmm6; movaps xmm2,xmm1; mulsd xmm2,[rdi+0x40]; movaps xmm0,xmm2; unpcklpd xmm0,xmm0
 mulpd xmm0,xmm3; subpd xmm11,xmm0; movaps xmm1,xmm4; mulsd xmm1,xmm2; subsd xmm12,xmm1
 movupd xmm1,[rdi+0x28]; mulpd xmm3,xmm6; addpd xmm3,xmm1; movupd [rdi+0x28],xmm3; mulsd xmm4,xmm5; addsd xmm4,[rdi+0x38]; movsd [rdi+0x38],xmm4
 add r8,1; cmp r8,r11; jl 3b
 movupd [r10+0x28],xmm11; movsd [r10+0x38],xmm12
5: add rdx,1; cmp rdx,r11; jl 2b
 call last
 add rbx,1; cmp rbx,rbp; jl 1b
 pop rbp; pop rbx; ret
last: movapd xmm10,[rip+dt]; xor edi,edi
6: mov rsi,[r9+rdi*8]; movupd xmm0,[rsi+0x28]; movupd xmm1,[rsi+0x10]; mulpd xmm0,xmm10; addpd xmm0,xmm1; movupd [rsi+0x10],xmm0; movsd xmm0,[rsi+0x38]; mulsd xmm0,xmm10; addsd xmm0,[rsi+0x20]; movsd [rsi+0x20],xmm0
 add rdi,1; cmp rdi,r11; jl 6b
 ret
# two bodies j at once
.globl twice
twice:
 push rbx; push rbp; push r12; push r13
 mov r9,rdi; mov r11,rsi; mov rbp,rdx; xor ebx,ebx; lea r13,[r11-1]
1: xor edx,edx
2: lea r8,[rdx+1]; cmp r8,r11; jge 5f
 mov r10,[r9+rdx*8]; movsd xmm11,[r10+0x28]; movsd xmm12,[r10+0x30]; movsd xmm13,[r10+0x38]
 cmp r8,r13; jge 4f
3: mov rdi,[r9+r8*8]; mov rsi,[r9+r8*8+8]
 movsd xmm0,[r10+0x10]; unpcklpd xmm0,xmm0; movsd xmm1,[rdi+0x10]; movhpd xmm1,[rsi+0x10]; subpd xmm0,xmm1
 movsd xmm1,[r10+0x18]; unpcklpd xmm1,xmm1; movsd xmm2,[rdi+0x18]; movhpd xmm2,[rsi+0x18]; subpd xmm1,xmm2
 movsd xmm2,[r10+0x20]; unpcklpd xmm2,xmm2; movsd xmm3,[rdi+0x20]; movhpd xmm3,[rsi+0x20]; subpd xmm2,xmm3
 movaps xmm3,xmm0; mulpd xmm3,xmm0; movaps xmm4,xmm1; mulpd xmm4,xmm1; addpd xmm3,xmm4; movaps xmm4,xmm2; mulpd xmm4,xmm2; addpd xmm3,xmm4; addpd xmm3,[rip+eps]
 sqrtpd xmm4,xmm3; mulpd xmm3,xmm4; movapd xmm4,[rip+dt]; divpd xmm4,xmm3
 movsd xmm5,[rdi+0x40]; movhpd xmm5,[rsi+0x40]; mulpd xmm5,xmm4; movsd xmm6,[r10+0x40]; unpcklpd xmm6,xmm6; mulpd xmm6,xmm4
.macro ONE d v o
 movaps xmm7,\d; mulpd xmm7,xmm5; subsd \v,xmm7; unpckhpd xmm7,xmm7; subsd \v,xmm7
 mulpd \d,xmm6; movsd xmm7,[rdi+\o]; movhpd xmm7,[rsi+\o]; addpd \d,xmm7; movlpd [rdi+\o],\d; movhpd [rsi+\o],\d
.endm
 ONE xmm0 xmm11 0x28
 ONE xmm1 xmm12 0x30
 ONE xmm2 xmm13 0x38
 add r8,2; cmp r8,r13; jl 3b
 cmp r8,r11; jge 7f
4: mov rdi,[r9+r8*8]
 movsd xmm0,[r10+0x10]; subsd xmm0,[rdi+0x10]; movsd xmm1,[r10+0x18]; subsd xmm1,[rdi+0x18]; movsd xmm2,[r10+0x20]; subsd xmm2,[rdi+0x20]
 movaps xmm3,xmm0; mulsd xmm3,xmm0; movaps xmm4,xmm1; mulsd xmm4,xmm1; addsd xmm3,xmm4; movaps xmm4,xmm2; mulsd xmm4,xmm2; addsd xmm3,xmm4; addsd xmm3,[rip+eps]
 sqrtsd xmm4,xmm3; mulsd xmm3,xmm4; movsd xmm4,[rip+dt]; divsd xmm4,xmm3
 movsd xmm5,[rdi+0x40]; mulsd xmm5,xmm4; mulsd xmm4,[r10+0x40]
.macro TWO d v o
 movaps xmm7,\d; mulsd xmm7,xmm5; subsd \v,xmm7; mulsd \d,xmm4; addsd \d,[rdi+\o]; movsd [rdi+\o],\d
.endm
 TWO xmm0 xmm11 0x28
 TWO xmm1 xmm12 0x30
 TWO xmm2 xmm13 0x38
7: movsd [r10+0x28],xmm11; movsd [r10+0x30],xmm12; movsd [r10+0x38],xmm13
5: add rdx,1; cmp rdx,r11; jl 2b
 mov r12,rbp; call last; mov rbp,r12
 add rbx,1; cmp rbx,rbp; jl 1b
 pop r13; pop r12; pop rbp; pop rbx; ret
.section .note.GNU-stack,"",@progbits
