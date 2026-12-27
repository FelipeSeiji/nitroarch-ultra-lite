// Minimal local file picker for Nitro applications. cc -Os dialog.c -lX11 -o nitro-dialog
#define _GNU_SOURCE
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <dirent.h>
#include <fnmatch.h>
#include <sys/stat.h>
#include <unistd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <limits.h>
#define LINES 16
static Display *d;
static Window win;
static GC gc;
static void rect(int x,int y,int w,int h,unsigned color){
    XSetForeground(d,gc,color);XFillRectangle(d,win,gc,x,y,w,h);
}
static void text(int x,int y,const char *s,unsigned color){
    XSetForeground(d,gc,color);XDrawString(d,win,gc,x,y,s,strlen(s));
}
static const unsigned bg=0x101920,ink=0xe8f0f4,green=0x63e2bc,muted=0xa0b4c3;
static char selected[65536],dir[PATH_MAX],path[PATH_MAX],input[PATH_MAX];
static int marked(const char *name,int toggle){
    size_t n=strlen(name)+1;
    for(char *s=selected;*s;s+=strlen(s)+1){
        if(strcmp(s,name))continue;
        if(toggle){
            size_t tail=sizeof selected-(s-selected)-n;
            memmove(s,s+n,tail);memset(selected+sizeof selected-n,0,n);
        }
        return 1;
    }
    if(toggle){
        size_t i=0;while(selected[i])i+=strlen(selected+i)+1;
        if(i+n>=sizeof selected)return -1;
        memcpy(selected+i,name,n);
    }
    return 0;
}
static int matches(const char *name,const char *filter){
    if(!filter||!*filter)return 1;
    char patterns[512];
    snprintf(patterns,sizeof patterns,"%s",filter);
    for(char *p=strtok(patterns," ;()");p;p=strtok(NULL," ;()"))
        if(!fnmatch(p,name,FNM_CASEFOLD))return 1;
    return 0;
}
static int browse(const char *start,const char *filter,int multi,int folder,int save){
    const char *home=getenv("HOME");
    if(home&&start&&start[0]=='/')chdir(start);
    if(!getcwd(dir,sizeof dir))return 1;
    if(save&&start&&strcmp(start,".")){
        const char *s=strrchr(start,'/');
        snprintf(input,sizeof input,"%s",s?s+1:start);
    }
    int offset=0,idx=0,hidden=0,all=0;
    char list[LINES][NAME_MAX+1];
    int subdir[LINES];
    for(;;){
        DIR *src=opendir(dir);if(!src)return 1;
        int count=0,skip=offset;
        struct dirent *e;
        while(count<LINES&&(e=readdir(src))){
            char *s=e->d_name;
            if(!strcmp(s,".")||strchr(s,'\n')||(!hidden&&s[0]=='.'&&strcmp(s,"..")))continue;
            struct stat st;
            if(fstatat(dirfd(src),s,&st,0))continue;
            int isdir=S_ISDIR(st.st_mode);
            if(!isdir&&(folder||!S_ISREG(st.st_mode)||(!all&&!matches(s,filter))))continue;
            if(skip){skip--;continue;}
            subdir[count]=isdir;
            strcpy(list[count++],s);
        }
        closedir(src);
        if(!count&&offset){offset--;continue;}
        if(idx>=count)idx=count-1;
        if(idx<0)idx=0;
        rect(0,0,730,560,bg);
        text(16,25,dir,green);
        text(16,49,"Home: inicio    Alt+Up: pasta acima    F2: ocultos    F3: todos os formatos    Esc: cancelar",muted);
        for(int i=0;i<count;i++){
            int y=62+i*26;
            if(i==idx)rect(8,y,714,26,0x274355);
            text(16,y+18,subdir[i]?"[+]":(marked(list[i],0)?"[x]":"   "),green);
            text(52,y+18,list[i],subdir[i]?green:ink);
        }
        rect(12,488,555,44,0x202f40);
        text(20,514,save?input:(folder?"Escolher pasta atual":multi?"Espaco marca arquivos. Enter confirma a selecao.":"Enter abre. Clique em uma pasta para entrar."),ink);
        rect(580,488,130,44,green);
        text(612,514,save?"Salvar":folder?"Escolher":"Abrir",bg);
        XEvent ev;XNextEvent(d,&ev);
        if(ev.type==ClientMessage)return 1;
        int choose=0,enter=0,mark=0,up=0;
        if(ev.type==ButtonPress){
            int y=ev.xbutton.y;
            if(ev.xbutton.button==4){if(offset>0)offset--;continue;}
            if(ev.xbutton.button==5){if(count==LINES)offset++;continue;}
            if(ev.xbutton.button!=1)continue;
            if(y>=488&&y<532&&ev.xbutton.x>=580)choose=1;
            else if(y>=62&&y<62+count*26){
                idx=(y-62)/26;
                if(multi&&!subdir[idx])mark=1;
                else if(save&&!subdir[idx])strcpy(input,list[idx]);
                else enter=1;
            }
        }
        if(ev.type==KeyPress){
            char buf[40];KeySym k;
            int n=XLookupString(&ev.xkey,buf,sizeof buf,&k,NULL);
            if(k==XK_Escape)return 1;
            if(k==XK_F2){hidden=!hidden;offset=idx=0;}
            else if(k==XK_F3){all=!all;offset=idx=0;}
            else if(k==XK_Home&&home){if(!chdir(home))goto moved;}
            else if(k==XK_Up&&(ev.xkey.state&Mod1Mask))up=1;
            else if(k==XK_Up){if(idx)idx--;else if(offset)offset--;}
            else if(k==XK_Down){if(idx+1<count)idx++;else if(count==LINES)offset++;}
            else if(k==XK_BackSpace){
                if(!save)up=1;
                else if(*input)input[strlen(input)-1]=0;
            }else if(k==XK_Return||k==XK_KP_Enter){
                if(folder||save||(multi&&selected[0]))choose=1;
                else enter=1;
            }else if(multi&&k==XK_space)mark=1;
            else if(save&&n>0&&buf[0]>=32&&strlen(input)+n<sizeof input)strncat(input,buf,n);
        }
        if(up){if(!chdir(".."))goto moved;continue;}
        if(mark&&count&&!subdir[idx]){
            if(marked(list[idx],1)<0)XBell(d,0);
            continue;
        }
        if(choose&&folder){puts(dir);return 0;}
        if(choose&&save&&*input){
            if(input[0]=='/')puts(input);
            else printf("%s/%s\n",dir,input);
            return 0;
        }
        if(choose&&multi&&*selected){
            for(char *s=selected;*s;s+=strlen(s)+1)printf("%s/%s\n",dir,s);
            return 0;
        }
        if(!(enter||choose)||!count)continue;
        if(subdir[idx]){
            if(chdir(list[idx]))continue;
moved:
            if(!getcwd(dir,sizeof dir))return 1;
            memset(selected,0,sizeof selected);idx=offset=0;
        }else if(!save){
            if(snprintf(path,sizeof path,"%s/%s",dir,list[idx])>=(int)sizeof path)return 1;
            puts(path);return 0;
        }
    }
}
int main(int argc,char **argv){
    if(argc<2)return 2;
    d=XOpenDisplay(NULL);if(!d)return 1;
    win=XCreateSimpleWindow(d,DefaultRootWindow(d),0,0,730,560,0,0,bg);
    gc=DefaultGC(d,DefaultScreen(d));
    Atom quit=XInternAtom(d,"WM_DELETE_WINDOW",False);
    XSetWMProtocols(d,win,&quit,1);XStoreName(d,win,"Nitro | Arquivos");
    XSelectInput(d,win,ExposureMask|KeyPressMask|ButtonPressMask);XMapWindow(d,win);
    int multi=0;
    for(int i=2;i<argc;i++)if(!strcmp(argv[i],"--multiple"))multi=1;
    return browse(argc>2?argv[2]:".",argc>3?argv[3]:"*",multi,!strcmp(argv[1],"--getexistingdirectory"),!strcmp(argv[1],"--getsavefilename"));
}
