import { inject, provide, ref, type InjectionKey, type Ref } from 'vue'

/**
 * The client state of the page chrome: the open tab, the tabs a refused save marked, and whether
 * the last save failed. Tabs, panels, the error indicator and nested
 * components read it; the outermost non-embedded page provides it.
 */
export interface PageChromeState {
    currentTab: Ref<number>
    errorTabs: Ref<number[]>
    saveFailed: Ref<boolean>
    /** The page is the outermost page of a modal (takes the modal chrome). */
    isModal: boolean
    /** The page sits inside another page (a list in a detail tab). */
    isNestedPage: boolean
    selectTab(tab: number): void
}

export const PAGE_CHROME_KEY: InjectionKey<PageChromeState> = Symbol.for('noerd.page.chrome')

export function providePageChrome(state: PageChromeState): void {
    provide(PAGE_CHROME_KEY, state)
}

export function usePageChrome(): PageChromeState | null {
    return inject(PAGE_CHROME_KEY, null)
}

/**
 * A tab state for chrome rendered outside any page (a tab bar in a hand-built
 * view): tab 1, no errors.
 */
export function standalonePageChrome(): PageChromeState {
    const currentTab = ref(1)

    return {
        currentTab,
        errorTabs: ref([]),
        saveFailed: ref(false),
        isModal: false,
        isNestedPage: false,
        selectTab: (tab) => {
            currentTab.value = tab
        },
    }
}
