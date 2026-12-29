#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#define F(n) void n(double**,long,long);
F(full) F(nouniq) F(aligned) F(reload) F(scalarv) F(scalaraligned) F(regs) F(twice)
static double now(){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e3+t.tv_nsec/1e6;}
int main(){ void(*f[])(double**,long,long)={full,nouniq,aligned,reload,scalarv,scalaraligned,regs,twice}; char*n[]={"full","nouniq","aligned","reload","scalarv","scalaraligned","regs","twice"};
 for(int s=72;s<=80;s+=(s==72?8:s==80?16:32)) for(int v=0;v<8;v++){ double best=1e9,e=0; for(int r=0;r<7;r++){ char*m=aligned_alloc(4096,8192); double*l[5]; for(int i=0;i<5;i++){ double*b=(double*)(m+64+s*i); l[i]=b; memset(b,0,72); *(int*)b=1; double k=i; double q[7]={k*1.5,3-k,k*k*.25,.1*k,.2,.05*k,1+k}; memcpy(b+2,q,56);} double t=now(); f[v](l,5,500000); t=now()-t; if(t<best)best=t; e=l[0][2]; free(m);} printf("%d %s %.2f %.9f\n",s,n[v],best,e);} }
