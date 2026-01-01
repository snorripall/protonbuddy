<script setup>
import { ref, reactive } from "vue";

const libraries = ref([
    {
        id: 1,
        name: "Main Steam Library",
        path: "/Users/snorri/Library/Application Support/Steam/steamapps/common",
        type: "steam",
    },
    {
        id: 2,
        name: "Epic Games Library",
        path: "/Users/snorri/Games/Epic",
        type: "epic",
    },
    {
        id: 3,
        name: "GOG Galaxy Library",
        path: "/Applications/GOG Galaxy/games",
        type: "gog",
    },
]);

const showModal = ref(false);
const newLib = reactive({
    name: "",
    path: "",
    type: "steam",
});

const addLibrary = () => {
    if (newLib.name && newLib.path && newLib.type) {
        libraries.value.push({
            ...newLib,
            id: Date.now(),
        });
        newLib.name = "";
        newLib.path = "";
        newLib.type = "steam";
        showModal.value = false;
    }
};

const removeLibrary = (id) => {
    libraries.value = libraries.value.filter((l) => l.id !== id);
};
</script>

<template>
    <div class="libraries-page">
        <h2>Libraries</h2>
        <p>Manage your game libraries.</p>
        <button class="add-btn" @click="showModal = true">+ Add Library</button>
        <ul class="libraries-list" v-if="libraries.length">
            <li v-for="lib in libraries" :key="lib.id" class="lib-item">
                <div class="lib-info">
                    <h3>{{ lib.name }}</h3>
                    <span class="lib-type">{{ lib.type.toUpperCase() }}</span>
                    <p class="lib-path">{{ lib.path.slice(-60) }}...</p>
                </div>
                <button class="remove-btn" @click="removeLibrary(lib.id)">
                    Remove
                </button>
            </li>
        </ul>
        <p v-else class="empty">No libraries added yet.</p>
    </div>

    <div v-if="showModal" class="modal-backdrop" @click="showModal = false">
        <div class="modal" @click.stop>
            <h3>Add New Library</h3>
            <form @submit.prevent="addLibrary">
                <label>
                    Name
                    <input v-model="newLib.name" required />
                </label>
                <label>
                    Path
                    <input
                        v-model="newLib.path"
                        type="text"
                        placeholder="/path/to/library"
                        required
                    />
                </label>
                <label>
                    Type
                    <select v-model="newLib.type" required>
                        <option value="steam">Steam</option>
                        <option value="epic">Epic</option>
                        <option value="gog">GOG</option>
                    </select>
                </label>
                <div class="modal-actions">
                    <button
                        type="button"
                        @click="
                            showModal = false;
                            newLib.name = '';
                            newLib.path = '';
                            newLib.type = 'steam';
                        "
                    >
                        Cancel
                    </button>
                    <button type="submit" class="add-btn">Add Library</button>
                </div>
            </form>
        </div>
    </div>
</template>

<style lang="scss" scoped>
.libraries-page {
    padding: 2rem;
    max-width: 1200px;
    margin: 0 auto;
}

.add-btn {
    background: #1a73e8;
    color: white;
    border: none;
    padding: 0.75rem 1.5rem;
    border-radius: 6px;
    font-size: 1rem;
    cursor: pointer;
    margin-bottom: 1.5rem;
    transition: background 0.2s;

    &:hover {
        background: #1557b0;
    }
}

.libraries-list {
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    list-style: none;
    padding: 0;
}

.lib-item {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: white;
    border: 1px solid #ddd;
    border-radius: 8px;
    padding: 1rem 1.5rem;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.1);
    flex: 1 1 400px;
    max-width: 500px;

    &:hover {
        box-shadow: 0 4px 12px rgba(0, 0, 0, 0.15);
    }

    h3 {
        margin: 0 0 0.25rem 0;
        font-size: 1.1rem;
    }

    .lib-type {
        background: #1a73e8;
        color: white;
        padding: 0.25rem 0.5rem;
        border-radius: 4px;
        font-size: 0.8rem;
        font-weight: bold;
    }

    .lib-path {
        margin: 0.5rem 0 0 0;
        font-size: 0.9rem;
        color: #666;
    }
}

.remove-btn {
    background: #e53935;
    color: white;
    border: none;
    padding: 0.5rem 1rem;
    border-radius: 4px;
    cursor: pointer;
    font-size: 0.9rem;

    &:hover {
        background: #c62828;
    }
}

.empty {
    text-align: center;
    color: #666;
    font-style: italic;
    margin-top: 2rem;
}

.modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
    backdrop-filter: blur(4px);
}

.modal {
    background: white;
    padding: 2rem;
    border-radius: 12px;
    box-shadow: 0 20px 40px rgba(0, 0, 0, 0.3);
    max-width: 500px;
    width: 90%;
    max-height: 90vh;
    overflow-y: auto;

    h3 {
        margin-top: 0;
        margin-bottom: 1.5rem;
    }

    form {
        display: grid;
        gap: 1rem;
    }

    label {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
        font-weight: 500;
    }

    input,
    select {
        padding: 0.75rem;
        border: 1px solid #ddd;
        border-radius: 6px;
        font-size: 1rem;

        &:focus {
            outline: none;
            border-color: #1a73e8;
            box-shadow: 0 0 0 3px rgba(26, 115, 232, 0.1);
        }
    }

    .modal-actions {
        display: flex;
        gap: 1rem;
        justify-content: flex-end;
        margin-top: 1rem;

        button[type="button"] {
            background: #f5f5f5;
            color: #666;
            border: 1px solid #ddd;

            &:hover {
                background: #e0e0e0;
            }
        }
    }
}

@media (max-width: 768px) {
    .libraries-list {
        flex-direction: column;
    }

    .lib-item {
        flex: none;
        max-width: 100%;
    }

    .modal {
        width: 95%;
        padding: 1.5rem;
    }
}
</style>
