<script setup lang="ts">
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { Editor, EditorContent } from '@tiptap/vue-3'
import StarterKit from '@tiptap/starter-kit'
import { __ } from '../../../runtime/i18n'
import { useScreen } from '../../../composables/useScreen'
import { onClickOutside } from '../../../composables/onClickOutside'
import { noerdLinkHref } from '../../../composables/form-values'
import ActionMenu from '../../ui/ActionMenu.vue'
import ActionMenuItem from '../../ui/ActionMenuItem.vue'
import XMark from '../../ui/icons/XMark.vue'

/**
 * The rich-text editor. The HTML goes to
 * the screen deferred (sent with the next action, e.g. store) instead of one
 * round trip per keystroke. `placeholders` (token => label) adds a menu that
 * inserts the token at the cursor.
 */
const props = withDefaults(
    defineProps<{
        /** The screen path the HTML binds to (`detailData.body` or `detailData.body.de`). */
        field: string
        readonly?: boolean
        hasError?: boolean | null
        placeholders?: Record<string, string> | null
    }>(),
    { readonly: false, hasError: null, placeholders: null },
)

const screen = useScreen()
const content = ref<string>(String(screen.get(props.field) ?? ''))
const linkUrl = ref('')
const showLinkInput = ref(false)
const updatedAt = ref(Date.now())
const linkBox = ref<HTMLElement | null>(null)

const hasError = computed(() => props.hasError ?? (screen.errors.value[props.field] ?? []).length > 0)
const frameClasses = computed(() => (hasError.value ? 'border-red-500' : 'border-gray-300'))
const placeholderEntries = computed(() => Object.entries(props.placeholders ?? {}))

const editor = shallowRef<Editor | null>(
    new Editor({
        extensions: [
            StarterKit.configure({
                heading: { levels: [1, 2, 3] },
                link: { openOnClick: false, defaultProtocol: 'https' },
            }),
        ],
        content: content.value,
        editable: !props.readonly,
        editorProps: {
            attributes: {
                class: 'rich-text focus:outline-none min-h-[150px] p-3 text-base sm:text-sm',
            },
        },
        onUpdate: ({ editor: instance }) => {
            // An empty document is stored as '', never "<p></p>" — otherwise a
            // required field passes validation and lists show a blank paragraph.
            content.value = instance.isEmpty ? '' : instance.getHTML()
            updatedAt.value = Date.now()
            screen.set(props.field, content.value)
        },
        onSelectionUpdate: () => {
            updatedAt.value = Date.now()
        },
    }),
)

// A value the SERVER changes (reset after save, "load template" actions) is
// pushed into the editor; echoes of our own updates are skipped.
watch(
    () => screen.get(props.field),
    (value) => {
        const next = String(value ?? '')
        if (next === content.value) {
            return
        }
        content.value = next
        editor.value?.commands.setContent(next, { emitUpdate: false })
    },
)

watch(
    () => props.readonly,
    (readonly) => editor.value?.setEditable(!readonly),
)

onClickOutside(linkBox, () => (showLinkInput.value = false))

onBeforeUnmount(() => {
    editor.value?.destroy()
    editor.value = null
})

function command() {
    return editor.value!.chain().focus()
}

function isActive(type: string, attrs: Record<string, unknown> = {}): boolean {
    return Boolean(updatedAt.value && editor.value?.isActive(type, attrs))
}

function setLink(): void {
    const href = noerdLinkHref(linkUrl.value)
    if (href) {
        command().setLink({ href }).run()
    }
    linkUrl.value = ''
    showLinkInput.value = false
}

function removeLink(): void {
    command().unsetLink().run()
    showLinkInput.value = false
}
</script>

<template>
    <div class="tiptap-wrapper">
        <div v-if="!readonly && editor" class="flex flex-wrap items-center gap-0.5 rounded-t-md border border-b-0 bg-gray-50 p-1" :class="frameClasses">
            <button
                v-for="level in [1, 2, 3] as const"
                :key="level"
                type="button"
                :class="{ 'bg-gray-200': isActive('heading', { level }) }"
                :aria-pressed="isActive('heading', { level })"
                class="rounded p-1.5 text-xs font-bold transition-colors hover:bg-gray-200"
                :title="__(`Heading ${level}`)"
                :aria-label="__(`Heading ${level}`)"
                @click.prevent="command().toggleHeading({ level }).run()"
            >
                H{{ level }}
            </button>

            <div class="mx-1 h-6 w-px bg-gray-300"></div>

            <button
                type="button"
                :class="{ 'bg-gray-200': isActive('bold') }"
                :aria-pressed="isActive('bold')"
                class="rounded p-1.5 transition-colors hover:bg-gray-200"
                :title="__('Bold')"
                :aria-label="__('Bold')"
                @click.prevent="command().toggleBold().run()"
            >
                <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 4h8a4 4 0 014 4 4 4 0 01-4 4H6z"></path>
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 12h9a4 4 0 014 4 4 4 0 01-4 4H6z"></path>
                </svg>
            </button>

            <button
                type="button"
                :class="{ 'bg-gray-200': isActive('italic') }"
                :aria-pressed="isActive('italic')"
                class="rounded p-1.5 transition-colors hover:bg-gray-200"
                :title="__('Italic')"
                :aria-label="__('Italic')"
                @click.prevent="command().toggleItalic().run()"
            >
                <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10 4h4m-2 0v16m-4 0h8"></path>
                </svg>
            </button>

            <div class="mx-1 h-6 w-px bg-gray-300"></div>

            <button
                type="button"
                :class="{ 'bg-gray-200': isActive('bulletList') }"
                :aria-pressed="isActive('bulletList')"
                class="rounded p-1.5 transition-colors hover:bg-gray-200"
                :title="__('Bullet List')"
                :aria-label="__('Bullet List')"
                @click.prevent="command().toggleBulletList().run()"
            >
                <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 6h16M4 12h16M4 18h16"></path>
                </svg>
            </button>

            <button
                type="button"
                :class="{ 'bg-gray-200': isActive('orderedList') }"
                :aria-pressed="isActive('orderedList')"
                class="rounded p-1.5 transition-colors hover:bg-gray-200"
                :title="__('Numbered List')"
                :aria-label="__('Numbered List')"
                @click.prevent="command().toggleOrderedList().run()"
            >
                <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M7 8h10M7 12h10M7 16h10M3 8h.01M3 12h.01M3 16h.01"></path>
                </svg>
            </button>

            <div class="mx-1 h-6 w-px bg-gray-300"></div>

            <button
                type="button"
                :class="{ 'bg-gray-200': isActive('blockquote') }"
                :aria-pressed="isActive('blockquote')"
                class="rounded p-1.5 transition-colors hover:bg-gray-200"
                :title="__('Blockquote')"
                :aria-label="__('Blockquote')"
                @click.prevent="command().toggleBlockquote().run()"
            >
                <svg class="h-4 w-4" fill="currentColor" viewBox="0 0 24 24">
                    <path
                        d="M4.583 17.321C3.553 16.227 3 15 3 13.011c0-3.5 2.457-6.637 6.03-8.188l.893 1.378c-3.335 1.804-3.987 4.145-4.247 5.621.537-.278 1.24-.375 1.929-.311 1.804.167 3.226 1.648 3.226 3.489a3.5 3.5 0 01-3.5 3.5c-1.073 0-2.099-.49-2.748-1.179zm10 0C13.553 16.227 13 15 13 13.011c0-3.5 2.457-6.637 6.03-8.188l.893 1.378c-3.335 1.804-3.987 4.145-4.247 5.621.537-.278 1.24-.375 1.929-.311 1.804.167 3.226 1.648 3.226 3.489a3.5 3.5 0 01-3.5 3.5c-1.073 0-2.099-.49-2.748-1.179z"
                    />
                </svg>
            </button>

            <button
                type="button"
                class="rounded p-1.5 transition-colors hover:bg-gray-200"
                :title="__('Horizontal Line')"
                :aria-label="__('Horizontal Line')"
                @click.prevent="command().setHorizontalRule().run()"
            >
                <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 12h14"></path>
                </svg>
            </button>

            <div class="mx-1 h-6 w-px bg-gray-300"></div>

            <div ref="linkBox" class="relative">
                <button
                    type="button"
                    :class="{ 'bg-gray-200': isActive('link') }"
                    :aria-pressed="isActive('link')"
                    class="rounded p-1.5 transition-colors hover:bg-gray-200"
                    :title="__('Link')"
                    :aria-label="__('Link')"
                    @click.prevent="showLinkInput = !showLinkInput"
                >
                    <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            stroke-width="2"
                            d="M13.828 10.172a4 4 0 00-5.656 0l-4 4a4 4 0 105.656 5.656l1.102-1.101m-.758-4.899a4 4 0 005.656 0l4-4a4 4 0 00-5.656-5.656l-1.1 1.1"
                        ></path>
                    </svg>
                </button>
                <div v-show="showLinkInput" class="absolute top-full left-0 z-10 mt-1 flex gap-2 rounded-md border border-gray-300 bg-white p-2 shadow-lg">
                    <input
                        v-model="linkUrl"
                        type="url"
                        placeholder="https://..."
                        class="w-48 rounded border border-gray-300 px-2 py-1 text-sm"
                        @keydown.enter.prevent="setLink()"
                    />
                    <button type="button" class="bg-brand-primary text-brand-primary-text rounded px-2 py-1 text-sm hover:opacity-90" @click.prevent="setLink()">
                        {{ __('OK') }}
                    </button>
                    <button
                        v-show="isActive('link')"
                        type="button"
                        class="rounded bg-red-600 px-2 py-1 text-sm text-white hover:bg-red-700"
                        :aria-label="__('Remove link')"
                        @click.prevent="removeLink()"
                    >
                        <XMark class="h-4 w-4" />
                    </button>
                </div>
            </div>

            <div class="mx-1 h-6 w-px bg-gray-300"></div>

            <button
                type="button"
                :class="{ 'bg-gray-200': isActive('code') }"
                :aria-pressed="isActive('code')"
                class="rounded p-1.5 transition-colors hover:bg-gray-200"
                :title="__('Inline Code')"
                :aria-label="__('Inline Code')"
                @click.prevent="command().toggleCode().run()"
            >
                <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10 20l4-16m4 4l4 4-4 4M6 16l-4-4 4-4"></path>
                </svg>
            </button>

            <template v-if="placeholderEntries.length > 0">
                <div class="mx-1 h-6 w-px bg-gray-300"></div>

                <ActionMenu align="left" width="w-64">
                    <template #trigger="{ toggle }">
                        <button
                            type="button"
                            class="flex items-center gap-1 rounded px-1.5 py-1 text-xs font-medium transition-colors hover:bg-gray-200"
                            :title="__('Insert placeholder')"
                            :aria-label="__('Insert placeholder')"
                            data-noerd-placeholder-menu
                            @click.prevent="toggle()"
                        >
                            <span class="font-mono">{ }</span>
                            {{ __('Placeholder') }}
                        </button>
                    </template>

                    <ActionMenuItem
                        v-for="[token, placeholderLabel] in placeholderEntries"
                        :key="token"
                        :data-noerd-placeholder="token"
                        @click.prevent="command().insertContent(token).run()"
                    >
                        <span class="flex-1">{{ __(placeholderLabel) }}</span>
                        <span class="font-mono text-xs text-gray-400">{{ token }}</span>
                    </ActionMenuItem>
                </ActionMenu>
            </template>

            <div class="flex-1"></div>

            <button
                type="button"
                class="rounded p-1.5 text-gray-500 transition-colors hover:bg-gray-200"
                :title="__('Clear Formatting')"
                :aria-label="__('Clear Formatting')"
                @click.prevent="command().unsetAllMarks().clearNodes().run()"
            >
                <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"></path>
                </svg>
            </button>
        </div>

        <EditorContent :editor="editor ?? undefined" class="border bg-white" :class="[readonly ? 'rounded-md' : 'rounded-b-md', frameClasses]" />
    </div>
</template>
